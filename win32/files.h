/*
 * files.h
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License version 2 as
 * published by the Free Software Foundation.
 */
#ifndef F2FS_WIN32_FILES_H
#define F2FS_WIN32_FILES_H

/* For sload.f2fs: nothing below this folder may stop it half way. */
int f2fs_check_source(const char *path);

/*
 * For dump.f2fs. The names are single names from the image. What fails prints
 * the reason and counts as an error.
 */
int f2fs_dump_begin(const char *path);
int f2fs_dump_enter(const char *name);
int f2fs_dump_create(const char *name);
void f2fs_dump_write(int fd, const void *buf, uint64_t offset, size_t len);
int f2fs_dump_close(const char *name, int fd, uint64_t size);
int f2fs_dump_symlink(const char *target, size_t len, const char *name);
int f2fs_dump_owner(const char *name, uint32_t mode, uint32_t uid,
		uint32_t gid);
void f2fs_dump_leave(void);
void f2fs_dump_end(void);
int f2fs_dump_errors(void);

#endif
