/* The "Luch Receiver" source: a Luch receiver on the network whose picture and sound are this source's.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later */
#include <obs-module.h>
#include <util/platform.h>
#include <util/threading.h>
#include <util/dstr.h>
#include <pthread.h>
#include <string.h>

#include "decode.h"
#include "luch_core.h"

#define S_NAME "network_name"
#define S_HEVC "codec_hevc"
#define S_AV1 "codec_av1"
#define S_HW "hw_decode"
#define S_MAX "max_size"
#define S_IDLE "idle"
#define S_STATUS "status"
#define S_PAIRED "paired"
#define S_FORGET "forget"
/* Not in the properties: for the smoke test and for people who know what they do. */
#define S_LISTEN "listen"
#define S_ANNOUNCE "announce"

#define T(s) obs_module_text(s)

struct luch_source {
	obs_source_t *source;
	luch_core *core;
	char *dir;

	pthread_mutex_t mutex; /* the decoder, the state, the settings below */
	struct luch_decoder *dec;
	bool hw;
	bool keep_last;
	enum luch_state state;
	char sender[256];
	char code[16];

	/* What the receiver runs with: a change starts it again. */
	struct dstr running_name;
	struct dstr running_codecs;
	uint32_t running_max_w, running_max_h;
	struct dstr running_listen;
	bool running_announce;
};

static const char *luch_get_name(void *unused)
{
	UNUSED_PARAMETER(unused);
	return T("LuchReceiver");
}

/* ---------- from the core's threads ---------- */

static int ev_video_open(void *ctx, const char *codec, uint32_t w, uint32_t h, char *decoder, size_t len)
{
	struct luch_source *s = ctx;
	pthread_mutex_lock(&s->mutex);
	luch_decoder_close(s->dec);
	s->dec = luch_decoder_open(codec, s->hw, decoder, len);
	bool ok = s->dec != NULL;
	pthread_mutex_unlock(&s->mutex);
	blog(ok ? LOG_INFO : LOG_WARNING, "[luch-obs] %s: %s %ux%u %s", obs_source_get_name(s->source), codec, w, h,
	     ok ? "opened" : "has no decoder here");
	return ok ? 0 : -1;
}

static int ev_video_frame(void *ctx, const uint8_t *data, size_t len, int keyframe, uint64_t ts)
{
	struct luch_source *s = ctx;
	pthread_mutex_lock(&s->mutex);
	int n = luch_decoder_push(s->dec, data, len, keyframe != 0, ts, s->source);
	pthread_mutex_unlock(&s->mutex);
	return n;
}

static void ev_video_close(void *ctx)
{
	struct luch_source *s = ctx;
	pthread_mutex_lock(&s->mutex);
	luch_decoder_close(s->dec);
	s->dec = NULL;
	bool keep = s->keep_last;
	pthread_mutex_unlock(&s->mutex);
	if (!keep)
		obs_source_output_video(s->source, NULL);
}

static void ev_audio(void *ctx, const int16_t *pcm, uint32_t frames, uint32_t channels, uint64_t ts)
{
	struct luch_source *s = ctx;
	struct obs_source_audio a = {0};
	a.data[0] = (const uint8_t *)pcm;
	a.frames = frames;
	a.speakers = channels == 1 ? SPEAKERS_MONO : SPEAKERS_STEREO;
	a.format = AUDIO_FORMAT_16BIT;
	a.samples_per_sec = 48000;
	a.timestamp = ts;
	obs_source_output_audio(s->source, &a);
}

static void refresh_properties(void *param)
{
	obs_weak_source_t *weak = param;
	obs_source_t *source = obs_weak_source_get_source(weak);
	if (source) {
		obs_source_update_properties(source);
		obs_source_release(source);
	}
	obs_weak_source_release(weak);
}

static void ev_state(void *ctx, enum luch_state state, const char *sender, const char *code)
{
	struct luch_source *s = ctx;
	pthread_mutex_lock(&s->mutex);
	s->state = state;
	snprintf(s->sender, sizeof(s->sender), "%s", sender);
	snprintf(s->code, sizeof(s->code), "%s", code);
	pthread_mutex_unlock(&s->mutex);
	if (state == LUCH_STATE_CODE)
		blog(LOG_INFO, "[luch-obs] %s: %s wants to pair; the code is in the source's properties",
		     obs_source_get_name(s->source), sender);
	/* The properties window is the UI's: refreshed there. */
	obs_queue_task(OBS_TASK_UI, refresh_properties, obs_source_get_weak_source(s->source), false);
}

static void ev_log(void *ctx, enum luch_log_level level, const char *msg)
{
	UNUSED_PARAMETER(ctx);
	blog((int)level, "%s", msg);
}

/* ---------- the receiver ---------- */

static void stop_core(struct luch_source *s)
{
	if (s->core) {
		luch_core_stop(s->core); /* no callback after this */
		s->core = NULL;
	}
	pthread_mutex_lock(&s->mutex);
	luch_decoder_close(s->dec);
	s->dec = NULL;
	s->state = LUCH_STATE_IDLE;
	s->sender[0] = s->code[0] = 0;
	pthread_mutex_unlock(&s->mutex);
}

static void max_of(const char *v, uint32_t *w, uint32_t *h)
{
	if (!v || sscanf(v, "%ux%u", w, h) != 2)
		*w = 3840, *h = 2160;
}

static void network_name(struct luch_source *s, obs_data_t *settings, struct dstr *out)
{
	const char *name = obs_data_get_string(settings, S_NAME);
	if (name && *name)
		dstr_copy(out, name);
	else
		dstr_printf(out, "OBS: %s", obs_source_get_name(s->source));
}

static void codecs_of(obs_data_t *settings, struct dstr *out)
{
	dstr_copy(out, "video/avc");
	if (obs_data_get_bool(settings, S_HEVC) && luch_decoder_available("video/hevc"))
		dstr_cat(out, ",video/hevc");
	if (obs_data_get_bool(settings, S_AV1) && luch_decoder_available("video/av01"))
		dstr_cat(out, ",video/av01");
}

static void start_core(struct luch_source *s)
{
	struct luch_core_events ev = {
		.ctx = s,
		.video_open = ev_video_open,
		.video_frame = ev_video_frame,
		.video_close = ev_video_close,
		.audio = ev_audio,
		.state = ev_state,
		.log = ev_log,
	};
	struct luch_core_config cfg = {
		.name = s->running_name.array,
		.dir = s->dir,
		.codecs = s->running_codecs.array,
		/* Decoded on the GPU when it can be, but only what the processor decodes too is offered: a sender then
		 * never picks a codec this computer cannot take. */
		.hw_codecs = "",
		.max_width = s->running_max_w,
		.max_height = s->running_max_h,
		.announce = s->running_announce ? 1 : 0,
		.listen = s->running_listen.array ? s->running_listen.array : "",
	};
	s->core = luch_core_start(&cfg, &ev);
	if (!s->core)
		blog(LOG_ERROR, "[luch-obs] %s: the receiver did not start", obs_source_get_name(s->source));
}

/* dstr_cmp on an empty dstr (NULL array) would read NULL. */
static bool same_text(const struct dstr *a, const char *b)
{
	return strcmp(a->array ? a->array : "", b ? b : "") == 0;
}

static void luch_update(void *data, obs_data_t *settings)
{
	struct luch_source *s = data;
	pthread_mutex_lock(&s->mutex);
	s->hw = obs_data_get_bool(settings, S_HW);
	s->keep_last = strcmp(obs_data_get_string(settings, S_IDLE), "keep") == 0;
	pthread_mutex_unlock(&s->mutex);

	struct dstr name = {0}, codecs = {0};
	network_name(s, settings, &name);
	codecs_of(settings, &codecs);
	uint32_t w, h;
	max_of(obs_data_get_string(settings, S_MAX), &w, &h);
	const char *listen = obs_data_get_string(settings, S_LISTEN);
	bool announce = obs_data_get_bool(settings, S_ANNOUNCE);
	bool same = s->core && same_text(&s->running_name, name.array) &&
		    same_text(&s->running_codecs, codecs.array) && s->running_max_w == w &&
		    s->running_max_h == h && same_text(&s->running_listen, listen) &&
		    s->running_announce == announce;
	if (!same) {
		stop_core(s);
		dstr_move(&s->running_name, &name);
		dstr_move(&s->running_codecs, &codecs);
		dstr_copy(&s->running_listen, listen);
		s->running_max_w = w;
		s->running_max_h = h;
		s->running_announce = announce;
		start_core(s);
	}
	dstr_free(&name);
	dstr_free(&codecs);
}

static void *luch_create(obs_data_t *settings, obs_source_t *source)
{
	struct luch_source *s = bzalloc(sizeof(*s));
	s->source = source;
	pthread_mutex_init(&s->mutex, NULL);
	/* Each source is a receiver of its own, known to senders by an id kept with the source. */
	struct dstr rel = {0};
	dstr_printf(&rel, "receivers/%s", obs_source_get_uuid(source));
	s->dir = obs_module_config_path(rel.array);
	dstr_free(&rel);
	os_mkdirs(s->dir);
	obs_source_set_async_unbuffered(source, true);
	luch_update(s, settings);
	return s;
}

static void luch_destroy(void *data)
{
	struct luch_source *s = data;
	stop_core(s);
	pthread_mutex_destroy(&s->mutex);
	dstr_free(&s->running_name);
	dstr_free(&s->running_codecs);
	dstr_free(&s->running_listen);
	bfree(s->dir);
	bfree(s);
}

static void luch_defaults(obs_data_t *settings)
{
	obs_data_set_default_string(settings, S_NAME, "");
	obs_data_set_default_bool(settings, S_HEVC, true);
	obs_data_set_default_bool(settings, S_AV1, true);
	obs_data_set_default_bool(settings, S_HW, true);
	obs_data_set_default_string(settings, S_MAX, "3840x2160");
	obs_data_set_default_string(settings, S_IDLE, "clear");
	obs_data_set_default_string(settings, S_LISTEN, "");
	obs_data_set_default_bool(settings, S_ANNOUNCE, true);
}

static bool forget_clicked(obs_properties_t *props, obs_property_t *p, void *data)
{
	UNUSED_PARAMETER(p);
	struct luch_source *s = data;
	/* The pins are read when the receiver starts: stopped, forgotten, started again. */
	stop_core(s);
	uint32_t n = luch_core_forget_all(s->dir);
	start_core(s);
	blog(LOG_INFO, "[luch-obs] %s: forgot %u paired sender(s)", obs_source_get_name(s->source), n);
	obs_property_t *paired = obs_properties_get(props, S_PAIRED);
	if (paired)
		obs_property_set_description(paired, T("PairedNone"));
	return true;
}

static obs_properties_t *luch_properties(void *data)
{
	struct luch_source *s = data;
	obs_properties_t *props = obs_properties_create();

	struct dstr status = {0};
	bool coding = false;
	if (s) {
		pthread_mutex_lock(&s->mutex);
		coding = s->state == LUCH_STATE_CODE;
		switch (s->state) {
		case LUCH_STATE_CODE:
			dstr_printf(&status, T("StatusCode"), s->code, s->sender);
			break;
		case LUCH_STATE_SHOWING:
			dstr_printf(&status, T("StatusShowing"), s->sender);
			break;
		default:
			dstr_printf(&status, T("StatusIdle"), s->running_name.array ? s->running_name.array : "");
		}
		pthread_mutex_unlock(&s->mutex);
		if (!s->core)
			dstr_copy(&status, T("StatusNotRunning"));
	}
	obs_property_t *p = obs_properties_add_text(props, S_STATUS, status.array ? status.array : "", OBS_TEXT_INFO);
	if (coding)
		obs_property_text_set_info_type(p, OBS_TEXT_INFO_WARNING);
	dstr_free(&status);

	p = obs_properties_add_text(props, S_NAME, T("NetworkName"), OBS_TEXT_DEFAULT);
	obs_property_set_long_description(p, T("NetworkName.Tip"));

	p = obs_properties_add_bool(props, S_HEVC, T("CodecHevc"));
	obs_property_set_enabled(p, luch_decoder_available("video/hevc"));
	p = obs_properties_add_bool(props, S_AV1, T("CodecAv1"));
	obs_property_set_enabled(p, luch_decoder_available("video/av01"));
	obs_properties_add_bool(props, S_HW, T("HardwareDecode"));

	p = obs_properties_add_list(props, S_MAX, T("MaxSize"), OBS_COMBO_TYPE_LIST, OBS_COMBO_FORMAT_STRING);
	obs_property_list_add_string(p, "1280x720", "1280x720");
	obs_property_list_add_string(p, "1920x1080", "1920x1080");
	obs_property_list_add_string(p, "2560x1440", "2560x1440");
	obs_property_list_add_string(p, "3840x2160", "3840x2160");

	p = obs_properties_add_list(props, S_IDLE, T("Idle"), OBS_COMBO_TYPE_LIST, OBS_COMBO_FORMAT_STRING);
	obs_property_list_add_string(p, T("Idle.Clear"), "clear");
	obs_property_list_add_string(p, T("Idle.Keep"), "keep");

	struct dstr paired = {0};
	char *names = s ? luch_core_paired(s->dir) : NULL;
	if (names && *names) {
		dstr_printf(&paired, T("Paired"), names);
		dstr_replace(&paired, "\n", ", ");
	} else {
		dstr_copy(&paired, T("PairedNone"));
	}
	luch_core_free_string(names);
	obs_properties_add_text(props, S_PAIRED, paired.array, OBS_TEXT_INFO);
	dstr_free(&paired);
	obs_properties_add_button(props, S_FORGET, T("Forget"), forget_clicked);
	return props;
}

/* For the smoke test and scripts: `luch_status` gives the state, the code and the TLS port. */
static void proc_status(void *data, calldata_t *cd)
{
	struct luch_source *s = data;
	pthread_mutex_lock(&s->mutex);
	calldata_set_int(cd, "state", s->state);
	calldata_set_string(cd, "code", s->code);
	calldata_set_string(cd, "sender", s->sender);
	pthread_mutex_unlock(&s->mutex);
	calldata_set_int(cd, "tls_port", s->core ? luch_core_tls_port(s->core) : 0);
}

static void *luch_create_with_procs(obs_data_t *settings, obs_source_t *source)
{
	struct luch_source *s = luch_create(settings, source);
	proc_handler_t *ph = obs_source_get_proc_handler(source);
	proc_handler_add(ph, "void luch_status(out int state, out string code, out string sender, out int tls_port)",
			 proc_status, s);
	return s;
}

struct obs_source_info luch_source_info = {
	.id = "luch_receiver",
	.type = OBS_SOURCE_TYPE_INPUT,
	.output_flags = OBS_SOURCE_ASYNC_VIDEO | OBS_SOURCE_AUDIO | OBS_SOURCE_DO_NOT_DUPLICATE,
	.get_name = luch_get_name,
	.create = luch_create_with_procs,
	.destroy = luch_destroy,
	.update = luch_update,
	.get_defaults = luch_defaults,
	.get_properties = luch_properties,
	.icon_type = OBS_ICON_TYPE_MEDIA,
};
