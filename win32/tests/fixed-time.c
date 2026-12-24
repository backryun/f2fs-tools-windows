/*
 * fixed-time.c
 *
 * Gives the Linux fsck.f2fs the time at which the Windows one ran, as repairs
 * store it: gcc -shared -fPIC -o fixed-time.so fixed-time.c
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License version 2 as
 * published by the Free Software Foundation.
 */
#include <stdlib.h>
#include <time.h>

time_t time(time_t *out)
{
	time_t now = atoll(getenv("F2FS_TIME"));

	if (out)
		*out = now;
	return now;
}
