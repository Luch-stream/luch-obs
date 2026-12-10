/* The plugin in a real libobs, headless (an X server such as Xvfb, OpenGL in software is enough): the module is
 * loaded, a "Luch Receiver" source made and put on the output, and a sender (core/examples/sender.rs) pairs with the
 * code the source shows and mirrors H.264 with Opus sound. Passes once the source is the stream's size and OBS's
 * mixer got the tone.
 *
 *     luch-receiver-smoke MODULE.so DATA_DIR SENDER FIXTURE.h264
 *
 * MODULE.so can also be found as OBS finds it, to check where a package put it:
 *
 *     luch-receiver-smoke --search BIN_PATH DATA_PATH SENDER FIXTURE.h264
 *
 * BIN_PATH and DATA_PATH are a module path as obs_add_module_path() takes them ("~/.config/obs-studio/plugins/
 * %module%/bin/64bit", ".../%module%/data"), or "-" for libobs's own (where distribution packages install).
 *
 * SPDX-License-Identifier: GPL-3.0-or-later */
#include <obs.h>
#include <obs-module.h>
#include <obs-nix-platform.h>
#include <util/platform.h>
#include <X11/Xlib.h>
#include <dlfcn.h>
#include <math.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static volatile long loud_frames;
static volatile long audio_frames;

static void on_audio(void *param, obs_source_t *source, const struct audio_data *a, bool muted)
{
	(void)param;
	(void)source;
	(void)muted;
	const float *left = (const float *)a->data[0];
	if (!left)
		return;
	audio_frames += a->frames;
	for (uint32_t i = 0; i < a->frames; i++) {
		if (fabsf(left[i]) > 0.05f) {
			loud_frames += a->frames;
			break;
		}
	}
}

/* The test's own directory (config, code file), removed however it ends. */
static char tmp[] = "/tmp/luch-smoke-XXXXXX";
static bool made_tmp;

static void remove_tmp(void)
{
	if (!made_tmp)
		return;
	char rm[96];
	snprintf(rm, sizeof(rm), "rm -rf '%s'", tmp);
	if (system(rm) != 0)
		fprintf(stderr, "SMOKE: %s left behind\n", tmp);
	made_tmp = false;
}

static int fail(const char *why)
{
	fprintf(stderr, "SMOKE FAIL: %s\n", why);
	remove_tmp();
	return 1;
}

struct found {
	char *bin, *data;
};

static void find_luch(void *param, const struct obs_module_info2 *info)
{
	struct found *f = param;
	if (!f->bin && strcmp(info->name, "luch-receiver") == 0) {
		f->bin = bstrdup(info->bin_path);
		f->data = bstrdup(info->data_path);
	}
}

int main(int argc, char **argv)
{
	bool search = argc == 6 && strcmp(argv[1], "--search") == 0;
	if (search) {
		argv++;
		argc--;
	}
	if (argc != 5) {
		fprintf(stderr, "usage: luch-receiver-smoke [--search] MODULE.so|BIN_PATH DATA_DIR|DATA_PATH SENDER "
				"FIXTURE.h264\n");
		return 2;
	}
	Display *dpy = XOpenDisplay(NULL);
	if (!dpy)
		return fail("no X display (run under xvfb-run)");
	obs_set_nix_platform(OBS_NIX_PLATFORM_X11_EGL);
	obs_set_nix_platform_display(dpy);
	/* The module's config (each receiver's id, certificate and pins) and the code file, in a directory of the
	 * test's own, removed at the end. */
	if (!mkdtemp(tmp))
		return fail("mkdtemp");
	made_tmp = true;
	char config[64], code_file[64];
	snprintf(config, sizeof(config), "%s/config", tmp);
	snprintf(code_file, sizeof(code_file), "%s/code", tmp);
	if (!obs_startup("en-US", config, NULL))
		return fail("obs_startup");

	struct obs_video_info ovi = {0};
	/* Unversioned only with the development files: Ubuntu's and ALT's OBS have only the versioned one. */
	static const char *const gl[] = {"libobs-opengl.so.30", "libobs-opengl.so.0", "libobs-opengl.so.1",
					  "libobs-opengl"};
	ovi.graphics_module = gl[3];
	for (size_t i = 0; i < sizeof(gl) / sizeof(gl[0]) - 1; i++) {
		void *h = dlopen(gl[i], RTLD_LAZY);
		if (h) {
			dlclose(h);
			ovi.graphics_module = gl[i];
			break;
		}
	}
	ovi.fps_num = 30;
	ovi.fps_den = 1;
	ovi.base_width = ovi.output_width = 640;
	ovi.base_height = ovi.output_height = 360;
	ovi.output_format = VIDEO_FORMAT_NV12;
	ovi.colorspace = VIDEO_CS_709;
	ovi.range = VIDEO_RANGE_PARTIAL;
	ovi.scale_type = OBS_SCALE_BICUBIC;
	ovi.gpu_conversion = true;
	int r = obs_reset_video(&ovi);
	if (r != OBS_VIDEO_SUCCESS) {
		fprintf(stderr, "obs_reset_video: %d\n", r);
		return fail("no video (OpenGL)");
	}
	struct obs_audio_info ai = {.samples_per_sec = 48000, .speakers = SPEAKERS_STEREO};
	if (!obs_reset_audio(&ai))
		return fail("no audio");

	if (search) {
		if (strcmp(argv[1], "-") != 0)
			obs_add_module_path(argv[1], argv[2]);
		/* Only this module is loaded: the others found there want OBS's window. */
		struct found found = {0};
		obs_find_modules2(find_luch, &found);
		if (!found.bin)
			return fail("OBS did not find luch-receiver where it looks for modules");
		printf("SMOKE found %s (data %s)\n", found.bin, found.data);
		obs_module_t *mod = NULL;
		int r = obs_open_module(&mod, found.bin, found.data);
		bfree(found.bin);
		bfree(found.data);
		if (r != MODULE_SUCCESS)
			return fail("the module found does not open");
		if (!obs_init_module(mod))
			return fail("the module found does not load");
	} else {
		obs_module_t *mod = NULL;
		if (obs_open_module(&mod, argv[1], argv[2]) != MODULE_SUCCESS)
			return fail("the module does not open");
		if (!obs_init_module(mod))
			return fail("the module does not load");
	}

	obs_data_t *settings = obs_data_create();
	obs_data_set_string(settings, "network_name", "OBS: Smoke");
	obs_data_set_string(settings, "listen", "127.0.0.1");
	obs_data_set_bool(settings, "announce", false);
	obs_source_t *src = obs_source_create("luch_receiver", "Smoke", settings, NULL);
	obs_data_release(settings);
	if (!src)
		return fail("no luch_receiver source");
	obs_set_output_source(0, src);
	obs_source_add_audio_capture_callback(src, on_audio, NULL);

	/* The receiver starts on the source's own thread: listening a moment later. */
	proc_handler_t *ph = obs_source_get_proc_handler(src);
	long long port = 0;
	for (int i = 0; i < 100 && port <= 0; i++) {
		calldata_t cd = {0};
		proc_handler_call(ph, "luch_status", &cd);
		port = calldata_int(&cd, "tls_port");
		calldata_free(&cd);
		if (port <= 0)
			os_sleep_ms(50);
	}
	if (port <= 0)
		return fail("the receiver does not listen");
	printf("SMOKE receiver on TLS port %lld\n", port);

	char port_s[24];
	snprintf(port_s, sizeof(port_s), "%lld", port);
	pid_t pid = fork();
	if (pid == 0) {
		execl(argv[3], argv[3], port_s, code_file, argv[4], "6", (char *)NULL);
		_exit(127);
	}

	bool wrote = false, sized = false, sounded = false;
	uint64_t until = os_gettime_ns() + 30000000000ULL;
	while (os_gettime_ns() < until && !(sized && sounded)) {
		calldata_t c = {0};
		proc_handler_call(ph, "luch_status", &c);
		const char *code = calldata_string(&c, "code");
		if (!wrote && calldata_int(&c, "state") == 1 && code && *code) {
			FILE *f = fopen(code_file, "w");
			if (f) {
				fputs(code, f);
				fclose(f);
				wrote = true;
				printf("SMOKE code shown: %s\n", code);
			}
		}
		calldata_free(&c);
		sized = obs_source_get_width(src) == 320 && obs_source_get_height(src) == 240;
		sounded = loud_frames >= 48000 / 2;
		os_sleep_ms(50);
	}
	printf("SMOKE source %ux%u, sound %ld frames (%ld loud)\n", obs_source_get_width(src),
	       obs_source_get_height(src), audio_frames, loud_frames);

	int status = 0;
	for (int i = 0; i < 200 && waitpid(pid, &status, WNOHANG) == 0; i++)
		os_sleep_ms(50);
	if (waitpid(pid, &status, WNOHANG) == 0) {
		kill(pid, SIGKILL);
		waitpid(pid, &status, 0);
	}
	obs_source_remove_audio_capture_callback(src, on_audio, NULL);
	obs_set_output_source(0, NULL);
	obs_source_release(src);
	obs_shutdown();
	XCloseDisplay(dpy);
	remove_tmp();

	if (!wrote)
		return fail("no pairing code shown");
	if (!sized)
		return fail("the picture did not reach the source");
	if (!sounded)
		return fail("the sound did not reach OBS's mixer");
	if (!WIFEXITED(status) || WEXITSTATUS(status) != 0)
		return fail("the sender failed");
	printf("SMOKE OK\n");
	return 0;
}
