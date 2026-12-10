/* luch-obs: a Luch receiver as an OBS source.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later */
#include <obs-module.h>

#include "luch_core.h"

OBS_DECLARE_MODULE()
OBS_MODULE_USE_DEFAULT_LOCALE("luch-receiver", "en-US")

extern struct obs_source_info luch_source_info;

MODULE_EXPORT const char *obs_module_description(void)
{
	return obs_module_text("Description");
}

bool obs_module_load(void)
{
	obs_register_source(&luch_source_info);
	blog(LOG_INFO, "[luch-obs] loaded (%s)", luch_core_version());
	return true;
}
