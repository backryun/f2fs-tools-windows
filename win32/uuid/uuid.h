/*
 * uuid.h
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License version 2 as
 * published by the Free Software Foundation.
 */
#ifndef F2FS_WIN32_UUID_H
#define F2FS_WIN32_UUID_H

/* <windows.h> has a uuid_t of its own. */
#define uuid_t f2fs_uuid_t
typedef unsigned char uuid_t[16];

/* All use the byte order of the text form, as libuuid does. */
void uuid_generate(uuid_t out);
int uuid_parse(const char *in, uuid_t out);
void uuid_unparse(const uuid_t uu, char *out);

#endif
