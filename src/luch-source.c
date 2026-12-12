/* The "Luch Receiver" source: a Luch receiver on the network whose picture and sound are this source's.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later */
#include <obs-module.h>
#include <util/platform.h>
#include <util/threading.h>
#include <util/dstr.h>
#include <pthread.h>
#include <string.h>
#include <time.h>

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
#define S_IFACE "iface"
/* Not in the properties: for the smoke test and for people who know what they do. */
#define S_LISTEN "listen"
#define S_ANNOUNCE "announce"

#define T(s) obs_module_text(s)

_Static_assert(LUCH_DECODER_WANTS_KEY == LUCH_WANTS_KEYFRAME, "the decoder's answer is passed to the core as it is");

/* What a receiver runs with: a change starts it again. */
struct luch_running {
	struct dstr name;
	struct dstr codecs;
	uint32_t max_w, max_h;
	struct dstr listen;
	struct dstr iface;
	bool announce;
};

struct luch_source {
	obs_source_t *source;
	obs_weak_source_t *weak; /* for tasks queued from the core's threads */
	char *dir;

	pthread_mutex_t mutex; /* the decoder, the state, what the properties show */
	struct luch_decoder *dec;
	uint32_t picture; /* the decoder's picture: calls for another are left alone */
	bool hw;
	bool keep_last;
	enum luch_state state;
	char sender[256];
	char code[16];
	bool running;
	uint16_t tls_port;
	char name[256];

	/* The receiver is started and stopped on a thread of its own, never on OBS's graphics thread (where
	 * settings are applied) nor while a name is being typed: a change waits RESTART_AFTER_NS for the next. */
	pthread_t worker;
	pthread_mutex_t want_mutex;
	pthread_cond_t want_cond;
	struct luch_running want; /* what it should run with */
	bool want_new;            /* `want` changed */
	bool want_forget;         /* forget the paired senders */
	uint64_t want_at;         /* when to act on it */
	bool quit;
	bool updated; /* the first settings came */
	bool worker_started;

	/* The worker's alone, and luch_destroy's once the worker is gone. */
	luch_core *core;
	struct luch_running run;
};

#define RESTART_AFTER_NS 600000000ULL

static const char *luch_get_name(void *unused)
{
	UNUSED_PARAMETER(unused);
	return T("LuchReceiver");
}

/* ---------- from the core's threads ---------- */

static int ev_video_open(void *ctx, uint32_t picture, const char *codec, uint32_t w, uint32_t h, char *decoder,
			 size_t len)
{
	struct luch_source *s = ctx;
	pthread_mutex_lock(&s->mutex);
	luch_decoder_close(s->dec);
	s->dec = luch_decoder_open(codec, s->hw, decoder, len);
	s->picture = picture;
	bool ok = s->dec != NULL;
	bool keep = s->keep_last;
	pthread_mutex_unlock(&s->mutex);
	/* No picture follows, nor a close for it: the one before goes now. */
	if (!ok && !keep)
		obs_source_output_video(s->source, NULL);
	blog(ok ? LOG_INFO : LOG_WARNING, "[luch-obs] %s: %s %ux%u %s", obs_source_get_name(s->source), codec, w, h,
	     ok ? "opened" : "has no decoder here");
	return ok ? 0 : -1;
}

static int ev_video_frame(void *ctx, uint32_t picture, const uint8_t *data, size_t len, int keyframe, uint64_t ts)
{
	struct luch_source *s = ctx;
	pthread_mutex_lock(&s->mutex);
	int n = picture == s->picture ? luch_decoder_push(s->dec, data, len, keyframe != 0, ts, s->source) : 0;
	pthread_mutex_unlock(&s->mutex);
	return n;
}

static void ev_video_close(void *ctx, uint32_t picture)
{
	struct luch_source *s = ctx;
	pthread_mutex_lock(&s->mutex);
	if (picture != s->picture) {
		/* An older picture's, closed after the next one opened. */
		pthread_mutex_unlock(&s->mutex);
		return;
	}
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

/* The properties window is the UI's: refreshed there, by a reference of the task's own. */
static void refresh_later(struct luch_source *s)
{
	obs_weak_source_addref(s->weak);
	obs_queue_task(OBS_TASK_UI, refresh_properties, s->weak, false);
}

static void ev_state(void *ctx, enum luch_state state, const char *sender, const char *code)
{
	struct luch_source *s = ctx;
	pthread_mutex_lock(&s->mutex);
	s->state = state;
	snprintf(s->sender, sizeof(s->sender), "%s", sender);
	snprintf(s->code, sizeof(s->code), "%s", code);
	pthread_mutex_unlock(&s->mutex);
	/* In the log too, as luch-recv tells it where there is no desktop to show it: a code is good for this one
	 * pairing only, and OBS can be run without its window (a remote machine, obs-websocket). */
	if (state == LUCH_STATE_CODE)
		blog(LOG_INFO, "[luch-obs] %s: %s wants to pair, code %s (also in the source's properties)",
		     obs_source_get_name(s->source), sender, code);
	refresh_later(s);
}

static void ev_log(void *ctx, enum luch_log_level level, const char *msg)
{
	UNUSED_PARAMETER(ctx);
	blog((int)level, "%s", msg);
}

/* ---------- the receiver ---------- */

static void running_free(struct luch_running *r)
{
	dstr_free(&r->name);
	dstr_free(&r->codecs);
	dstr_free(&r->listen);
	dstr_free(&r->iface);
}

static void running_copy(struct luch_running *to, const struct luch_running *from)
{
	dstr_copy_dstr(&to->name, &from->name);
	dstr_copy_dstr(&to->codecs, &from->codecs);
	dstr_copy_dstr(&to->listen, &from->listen);
	dstr_copy_dstr(&to->iface, &from->iface);
	to->max_w = from->max_w;
	to->max_h = from->max_h;
	to->announce = from->announce;
}

/* dstr_cmp on an empty dstr (NULL array) would read NULL. */
static bool same_text(const struct dstr *a, const struct dstr *b)
{
	return strcmp(a->array ? a->array : "", b->array ? b->array : "") == 0;
}

static bool running_same(const struct luch_running *a, const struct luch_running *b)
{
	return same_text(&a->name, &b->name) && same_text(&a->codecs, &b->codecs) && a->max_w == b->max_w &&
	       a->max_h == b->max_h && same_text(&a->listen, &b->listen) && same_text(&a->iface, &b->iface) &&
	       a->announce == b->announce;
}

/* On the worker, or in luch_destroy after it (`clear`: false, the source is going anyway). */
static void stop_core(struct luch_source *s, bool clear)
{
	if (s->core) {
		luch_core_stop(s->core); /* no callback after this */
		s->core = NULL;
	}
	pthread_mutex_lock(&s->mutex);
	luch_decoder_close(s->dec);
	s->dec = NULL;
	s->picture = 0;
	s->state = LUCH_STATE_IDLE;
	s->sender[0] = s->code[0] = 0;
	s->running = false;
	s->tls_port = 0;
	bool keep = s->keep_last;
	pthread_mutex_unlock(&s->mutex);
	if (clear) {
		if (!keep)
			obs_source_output_video(s->source, NULL);
		refresh_later(s);
	}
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

/* On the worker. */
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
		.name = s->run.name.array,
		.dir = s->dir,
		.codecs = s->run.codecs.array,
		/* Decoded on the GPU when it can be, but only what the processor decodes too is offered: a sender then
		 * never picks a codec this computer cannot take. */
		.hw_codecs = "",
		.max_width = s->run.max_w,
		.max_height = s->run.max_h,
		.announce = s->run.announce ? 1 : 0,
		.listen = s->run.listen.array ? s->run.listen.array : "",
		.iface = s->run.iface.array ? s->run.iface.array : "",
	};
	s->core = luch_core_start(&cfg, &ev);
	if (!s->core)
		blog(LOG_ERROR, "[luch-obs] %s: the receiver did not start", obs_source_get_name(s->source));
	pthread_mutex_lock(&s->mutex);
	s->running = s->core != NULL;
	s->tls_port = s->core ? luch_core_tls_port(s->core) : 0;
	snprintf(s->name, sizeof(s->name), "%s", s->run.name.array ? s->run.name.array : "");
	pthread_mutex_unlock(&s->mutex);
	refresh_later(s);
}

static void *worker_main(void *data)
{
	struct luch_source *s = data;
	os_set_thread_name("luch-obs: receiver");
	struct luch_running next = {0};
	pthread_mutex_lock(&s->want_mutex);
	for (;;) {
		while (!s->quit && !s->want_new && !s->want_forget)
			pthread_cond_wait(&s->want_cond, &s->want_mutex);
		if (s->quit)
			break;
		/* A change waits for the next one, until none comes for a while. */
		uint64_t now = os_gettime_ns();
		if (!s->want_forget && now < s->want_at) {
			struct timespec until;
			clock_gettime(CLOCK_MONOTONIC, &until);
			uint64_t ns = (uint64_t)until.tv_nsec + (s->want_at - now);
			until.tv_sec += (time_t)(ns / 1000000000ULL);
			until.tv_nsec = (long)(ns % 1000000000ULL);
			pthread_cond_timedwait(&s->want_cond, &s->want_mutex, &until);
			continue;
		}
		bool forget = s->want_forget;
		running_copy(&next, &s->want);
		s->want_new = s->want_forget = false;
		pthread_mutex_unlock(&s->want_mutex);

		if (forget) {
			/* The pins are read when the receiver starts: stopped, forgotten, started again. */
			stop_core(s, true);
			uint32_t n = luch_core_forget_all(s->dir);
			blog(LOG_INFO, "[luch-obs] %s: forgot %u paired sender(s)", obs_source_get_name(s->source), n);
		}
		if (forget || !s->core || !running_same(&s->run, &next)) {
			stop_core(s, true);
			running_copy(&s->run, &next);
			start_core(s);
		}
		pthread_mutex_lock(&s->want_mutex);
	}
	pthread_mutex_unlock(&s->want_mutex);
	running_free(&next);
	return NULL;
}

static void luch_update(void *data, obs_data_t *settings)
{
	struct luch_source *s = data;
	pthread_mutex_lock(&s->mutex);
	s->hw = obs_data_get_bool(settings, S_HW);
	s->keep_last = strcmp(obs_data_get_string(settings, S_IDLE), "keep") == 0;
	pthread_mutex_unlock(&s->mutex);

	struct luch_running r = {0};
	network_name(s, settings, &r.name);
	codecs_of(settings, &r.codecs);
	max_of(obs_data_get_string(settings, S_MAX), &r.max_w, &r.max_h);
	dstr_copy(&r.listen, obs_data_get_string(settings, S_LISTEN));
	dstr_copy(&r.iface, obs_data_get_string(settings, S_IFACE));
	r.announce = obs_data_get_bool(settings, S_ANNOUNCE);

	pthread_mutex_lock(&s->want_mutex);
	if (!running_same(&s->want, &r)) {
		running_free(&s->want);
		s->want = r;
		/* The first start at once; a change once the typing stops. */
		s->want_at = s->updated ? os_gettime_ns() + RESTART_AFTER_NS : 0;
		s->updated = true;
		s->want_new = true;
		pthread_cond_signal(&s->want_cond);
	} else {
		running_free(&r);
	}
	pthread_mutex_unlock(&s->want_mutex);
}

static void *luch_create(obs_data_t *settings, obs_source_t *source)
{
	struct luch_source *s = bzalloc(sizeof(*s));
	s->source = source;
	s->weak = obs_source_get_weak_source(source);
	pthread_mutex_init(&s->mutex, NULL);
	pthread_mutex_init(&s->want_mutex, NULL);
	/* Waited on with deadlines on the monotonic clock: a change of the wall clock moves no restart. */
	pthread_condattr_t attr;
	pthread_condattr_init(&attr);
	pthread_condattr_setclock(&attr, CLOCK_MONOTONIC);
	pthread_cond_init(&s->want_cond, &attr);
	pthread_condattr_destroy(&attr);
	/* Each source is a receiver of its own, known to senders by an id kept with the source. */
	struct dstr rel = {0};
	dstr_printf(&rel, "receivers/%s", obs_source_get_uuid(source));
	s->dir = obs_module_config_path(rel.array);
	dstr_free(&rel);
	os_mkdirs(s->dir);
	obs_source_set_async_unbuffered(source, true);
	luch_update(s, settings);
	s->worker_started = pthread_create(&s->worker, NULL, worker_main, s) == 0;
	if (!s->worker_started)
		blog(LOG_ERROR, "[luch-obs] %s: no thread for the receiver", obs_source_get_name(source));
	return s;
}

static void luch_destroy(void *data)
{
	struct luch_source *s = data;
	pthread_mutex_lock(&s->want_mutex);
	s->quit = true;
	pthread_cond_signal(&s->want_cond);
	pthread_mutex_unlock(&s->want_mutex);
	if (s->worker_started)
		pthread_join(s->worker, NULL);
	stop_core(s, false);
	pthread_cond_destroy(&s->want_cond);
	pthread_mutex_destroy(&s->want_mutex);
	pthread_mutex_destroy(&s->mutex);
	running_free(&s->want);
	running_free(&s->run);
	obs_weak_source_release(s->weak);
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
	obs_data_set_default_string(settings, S_IFACE, "");
	obs_data_set_default_bool(settings, S_ANNOUNCE, true);
}

static bool forget_clicked(obs_properties_t *props, obs_property_t *p, void *data)
{
	UNUSED_PARAMETER(p);
	struct luch_source *s = data;
	/* On the worker: stopping the receiver can take a moment. */
	pthread_mutex_lock(&s->want_mutex);
	s->want_forget = true;
	pthread_cond_signal(&s->want_cond);
	pthread_mutex_unlock(&s->want_mutex);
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
		bool running = s->running;
		switch (s->state) {
		case LUCH_STATE_CODE:
			dstr_printf(&status, T("StatusCode"), s->code, s->sender);
			break;
		case LUCH_STATE_SHOWING:
			dstr_printf(&status, T("StatusShowing"), s->sender);
			break;
		default:
			dstr_printf(&status, T("StatusIdle"), s->name);
		}
		pthread_mutex_unlock(&s->mutex);
		if (!running)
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

	/* Where it is announced: the automatic choice (LAN interfaces, never Docker's or a VM's bridge), or one. */
	p = obs_properties_add_list(props, S_IFACE, T("Interface"), OBS_COMBO_TYPE_LIST, OBS_COMBO_FORMAT_STRING);
	obs_property_set_long_description(p, T("Interface.Tip"));
	obs_property_list_add_string(p, T("Interface.Auto"), "");
	char *ifaces = luch_core_interfaces();
	for (char *name = ifaces, *next; name && *name; name = next) {
		next = strchr(name, '\n');
		if (next)
			*next++ = '\0';
		obs_property_list_add_string(p, name, name);
	}
	luch_core_free_string(ifaces);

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
	calldata_set_int(cd, "tls_port", s->tls_port);
	pthread_mutex_unlock(&s->mutex);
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
