/*
 * compat.h
 *
 * Forced include (cl /FI) of the MSVC build. It stands in for config.h and
 * supplies the POSIX names that the tools use.
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License version 2 as
 * published by the Free Software Foundation.
 */
#ifndef F2FS_WIN32_COMPAT_H
#define F2FS_WIN32_COMPAT_H

#if !defined(_MSC_VER) || !defined(_M_X64)
#error "This header is only for MSVC x64 builds."
#endif

/*
 * The CRT would declare POSIX names with a 32-bit off_t and struct stat.
 * The build turns those off, and the ones needed are declared below.
 */
#if !defined(_CRT_DECLARE_NONSTDC_NAMES) || _CRT_DECLARE_NONSTDC_NAMES
#error "Build with /D_CRT_DECLARE_NONSTDC_NAMES=0."
#endif

#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <sys/types.h>
#include <sys/stat.h>

/* What configure would find. */
#define HAVE_FSYNC 1
#define HAVE_GETUID 1
#define HAVE_GETGID 1
#define HAVE_PREAD 1
#define HAVE_PWRITE 1
#define HAVE_CLOCK_GETTIME 1
#define HAVE_CLOCK_BOOTTIME 1
#define HAVE_LIBUUID 1
#define HAVE_UUID_UUID_H 1
#define HAVE_BYTESWAP_H 0
#define HAVE_DECL_BSWAP_64 0

/* GCC keywords and builtins */
#define typeof __typeof__
#define fallthrough do {} while (0)
#define __attribute__(x)	/* f2fs_fs.h packs its structures with a pragma */
#define __builtin_bswap64(x) _byteswap_uint64(x)
#define __builtin_return_address(level) _ReturnAddress()
void *_ReturnAddress(void);
#pragma intrinsic(_ReturnAddress)

/* x64 Windows is little endian. */
#define __LITTLE_ENDIAN 1234
#define __BIG_ENDIAN 4321
#define __BYTE_ORDER __LITTLE_ENDIAN

/* An empty annotation of <sal.h>, and a field name in fsck/xattr.h */
#undef __reserved

typedef int64_t off_t;
typedef int64_t ssize_t;
typedef unsigned short mode_t;

/* All of it in 64 bits, unlike in the CRT */
struct f2fs_stat {
	uint64_t st_dev;
	uint64_t st_ino;
	uint32_t st_mode;
	uint32_t st_nlink;
	uint32_t st_uid;
	uint32_t st_gid;
	int64_t st_size;
	int64_t st_mtime;
};
#define stat f2fs_stat

#define S_IFMT   0170000
#define S_IFSOCK 0140000
#define S_IFLNK  0120000
#define S_IFREG  0100000
#define S_IFBLK  0060000
#define S_IFDIR  0040000
#define S_IFCHR  0020000
#define S_IFIFO  0010000
#define S_ISTYPE(mode, type) (((mode) & S_IFMT) == (type))
#define S_ISSOCK(mode) S_ISTYPE(mode, S_IFSOCK)
#define S_ISLNK(mode)  S_ISTYPE(mode, S_IFLNK)
#define S_ISREG(mode)  S_ISTYPE(mode, S_IFREG)
#define S_ISBLK(mode)  S_ISTYPE(mode, S_IFBLK)
#define S_ISDIR(mode)  S_ISTYPE(mode, S_IFDIR)
#define S_ISCHR(mode)  S_ISTYPE(mode, S_IFCHR)
#define S_ISFIFO(mode) S_ISTYPE(mode, S_IFIFO)

#define S_ISUID 04000
#define S_ISGID 02000
#define S_ISVTX 01000
#define S_IRWXU 0700
#define S_IRWXG 0070
#define S_IRWXO 0007

#define O_RDONLY 0x0000
#define O_WRONLY 0x0001
#define O_RDWR   0x0002
#define O_CREAT  0x0100
#define O_TRUNC  0x0200

#define PATH_MAX 4096

#define strdup _strdup
#define strcasecmp _stricmp
#define strncasecmp _strnicmp

/* glibc goes through a 64-bit long, so -R 0:4294967294 works there. */
#define atoi(text) ((int)strtoll(text, NULL, 10))

ssize_t pread(int fd, void *buf, size_t count, off_t offset);
ssize_t pwrite(int fd, const void *buf, size_t count, off_t offset);
int fsync(int fd);
int close(int fd);
ssize_t read(int fd, void *buf, size_t count);
ssize_t write(int fd, const void *buf, size_t count);
int asprintf(char **out, const char *format, ...);
void *tsearch(const void *key, void **root,
		int (*compare)(const void *, const void *));

/* files.c */
struct dirent {
	char *d_native;		/* the name in Windows, for paths */
	char d_name[256];	/* the name in F2FS */
};
int open(const char *path, int flags, ...);
int lstat(const char *path, struct stat *st);
ssize_t readlink(const char *path, char *buf, size_t size);
int alphasort(const struct dirent **a, const struct dirent **b);
int scandir(const char *path, struct dirent ***list,
		int (*filter)(const struct dirent *),
		int (*compare)(const struct dirent **, const struct dirent **));

/* mkfs and fsck make root own what they create, as they do on Linux. */
static inline unsigned int getuid(void) { return 0; }
static inline unsigned int getgid(void) { return 0; }

#define CLOCK_BOOTTIME 7
int clock_gettime(int clock, struct timespec *now);

/* -r promises the same checkpoint version everywhere, so use glibc's values. */
#define srand f2fs_srand
#define rand f2fs_rand
void f2fs_srand(unsigned int seed);
int f2fs_rand(void);

/* Linux passes on only the low 8 bits of an exit status. */
static inline __declspec(noreturn) void f2fs_exit(int status)
{
	exit(status & 0xff);
}
#define exit(status) f2fs_exit(status)

/* korean.c: the same output, or in Korean with F2FS_LANG=ko */
int f2fs_printf(const char *format, ...);
int f2fs_fprintf(FILE *file, const char *format, ...);
#define printf f2fs_printf
#define fprintf f2fs_fprintf

/* compat.c has the real main(), which prepares the console first. */
#define main f2fs_main
int f2fs_main(int argc, char *argv[]);

/* image.c */
int f2fs_zero_image(int fd, uint64_t bytes);
int f2fs_names_device(const char *path);

/* files.c: the full path, or the end of the program if it is a device */
char *f2fs_absolute_path(const char *path);

/* The last part of a path without ".exe", in lower case. */
char *f2fs_program_name(const char *path);

#endif
