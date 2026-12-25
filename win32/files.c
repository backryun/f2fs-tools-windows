/*
 * files.c
 *
 * Files and folders outside of the image for the MSVC build: where dump.f2fs
 * puts files, and where sload.f2fs gets them.
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License version 2 as
 * published by the Free Software Foundation.
 */
#include <errno.h>
#include <fcntl.h>
#include <io.h>
#include <stdarg.h>
#include <windows.h>
#include <winioctl.h>
#include <winternl.h>
#undef min
#undef max
#include <f2fs_fs.h>
#include "files.h"

/* What Windows allows in a path, and in a part of it */
#define MAX_WIDE_PATH 32767
#define MAX_WIDE_NAME 255

#define SHARE_ALL (FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)

static int set_errno(DWORD error)
{
	switch (error) {
	case ERROR_FILE_NOT_FOUND:
	case ERROR_PATH_NOT_FOUND:
		errno = ENOENT;
		break;
	case ERROR_ACCESS_DENIED:
	case ERROR_SHARING_VIOLATION:
		errno = EACCES;
		break;
	case ERROR_FILE_EXISTS:
	case ERROR_ALREADY_EXISTS:
		errno = EEXIST;
		break;
	case ERROR_NOT_ENOUGH_MEMORY:
		errno = ENOMEM;
		break;
	default:
		errno = EIO;
	}
	return -1;
}

static void *allocate(size_t size)
{
	void *memory = malloc(size);

	if (!memory) {
		MSG(0, "\tError: Out of memory\n");
		exit(-1);
	}
	return memory;
}

/*
 * Names
 *
 * A name in F2FS is any bytes but '/' and NUL. What Windows does not take is
 * moved to U+F000 plus the byte, as WSL and Cygwin do it, so that sload.f2fs
 * finds the same name again. This also goes for bytes that are not UTF-8, and
 * for characters that would be taken for moved ones otherwise.
 */
#define ESCAPE 0xf000

static bool is_illegal(unsigned int c)
{
	return c < 0x20 || (c < 0x80 && strchr("\"*:<>?|\\/", c));
}

/* CON, com1.txt and the like belong to devices in every folder. */
static bool is_reserved(const wchar_t *name)
{
	static const wchar_t *const devices[] = {
		L"CON", L"PRN", L"AUX", L"NUL", L"CONIN$", L"CONOUT$",
	};
	size_t len = wcscspn(name, L".:");
	int i;

	while (len && name[len - 1] == ' ')
		len--;
	for (i = 0; i < ARRAYSIZE(devices); i++)
		if (len == wcslen(devices[i]) &&
				!_wcsnicmp(name, devices[i], len))
			return true;
	return len == 4 && (!_wcsnicmp(name, L"COM", 3) ||
			!_wcsnicmp(name, L"LPT", 3)) &&
		wcschr(L"0123456789\u00b9\u00b2\u00b3", name[3]);
}

/* Returns the length of a valid UTF-8 character, or 0. */
static int read_utf8(const unsigned char *in, size_t size, unsigned int *out)
{
	static const unsigned int least[] = { 0, 0, 0x80, 0x800, 0x10000 };
	int len, i;

	if (in[0] < 0x80) {
		*out = in[0];
		return 1;
	}
	len = in[0] >= 0xf0 ? 4 : in[0] >= 0xe0 ? 3 : 2;
	if (in[0] < 0xc2 || in[0] > 0xf4 || (size_t)len > size)
		return 0;
	*out = in[0] & (0x7f >> len);
	for (i = 1; i < len; i++) {
		if ((in[i] & 0xc0) != 0x80)
			return 0;
		*out = *out << 6 | (in[i] & 0x3f);
	}
	if (*out < least[len] || *out > 0x10ffff ||
			(*out >= 0xd800 && *out <= 0xdfff))
		return 0;
	return len;
}

/* Whether U+F000 plus this byte always stands for the byte */
static bool is_moved(unsigned int byte)
{
	return byte && byte <= 0xff && byte != '/' &&
		(byte >= 0x80 || is_illegal(byte));
}

static int name_to_windows(const char *name, wchar_t out[MAX_WIDE_NAME + 1],
		bool move_all)
{
	const unsigned char *in = (const unsigned char *)name;
	size_t left = strlen(name);
	int n = 0;

	while (left) {
		wchar_t units[4];
		unsigned int c;
		int count = 0, i;
		int len = read_utf8(in, left, &c);

		if (!len || is_moved(c - ESCAPE) ||
				(move_all && c >= ESCAPE && c <= ESCAPE + 0xff)) {
			len = len ? len : 1;
			for (i = 0; i < len; i++)
				units[count++] = (wchar_t)(ESCAPE + in[i]);
		} else if (is_illegal(c)) {
			units[count++] = (wchar_t)(ESCAPE + c);
		} else if (c >= 0x10000) {
			units[count++] = (wchar_t)(0xd7c0 + (c >> 10));
			units[count++] = (wchar_t)(0xdc00 + (c & 0x3ff));
		} else {
			units[count++] = (wchar_t)c;
		}
		if (n + count > MAX_WIDE_NAME)
			return -1;
		for (i = 0; i < count; i++)
			out[n++] = units[i];
		in += len;
		left -= len;
	}
	out[n] = 0;
	/* Windows drops these from the end of a name. */
	if (n && (out[n - 1] == '.' || out[n - 1] == ' '))
		out[n - 1] += ESCAPE;
	if (is_reserved(out))
		out[0] += ESCAPE;
	return n;
}

/*
 * The other way. Returns the length, or -1 if the name does not fit into F2FS
 * or is no valid UTF-16.
 */
static int name_from_windows(const wchar_t *name, char out[F2FS_NAME_LEN + 1])
{
	wchar_t plain[MAX_WIDE_NAME + 1];
	size_t count = wcslen(name), i;
	int n = 0;

	if (count > MAX_WIDE_NAME)
		return -1;
	wcscpy(plain, name);
	if (plain[0] >= ESCAPE && plain[0] < ESCAPE + 0x80) {
		plain[0] -= ESCAPE;
		if (!is_reserved(plain))
			plain[0] += ESCAPE;
	}
	if (count && (plain[count - 1] == ESCAPE + '.' ||
				plain[count - 1] == ESCAPE + ' '))
		plain[count - 1] -= ESCAPE;
	/* These two are never files. */
	if (!wcscmp(plain, L".") || !wcscmp(plain, L".."))
		wcscpy(plain, name);

	for (i = 0; i < count; i++) {
		unsigned int c = plain[i], byte = c - ESCAPE;
		char bytes[4];
		int len;

		if (is_moved(byte)) {
			bytes[0] = (char)byte;
			len = 1;
		} else {
			int units = c >= 0xd800 && c <= 0xdbff ? 2 : 1;

			len = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS,
					plain + i, units, bytes, sizeof(bytes),
					NULL, NULL);
			if (!len)
				return -1;
			i += units - 1;
		}
		if (n + len > F2FS_NAME_LEN)
			return -1;
		memcpy(out + n, bytes, len);
		n += len;
	}
	out[n] = 0;
	return n;
}

/*
 * Returns the length, or -1 if the name is too long for Windows. Whether some
 * characters stand for others depends on the place, so look what comes back.
 */
static int safe_name(const char *name, wchar_t out[MAX_WIDE_NAME + 1])
{
	char back[F2FS_NAME_LEN + 1];
	int len = name_to_windows(name, out, false);

	if (len < 0 || (name_from_windows(out, back) >= 0 &&
				!strcmp(name, back)))
		return len;
	return name_to_windows(name, out, true);
}

/*
 * Paths
 */

/*
 * The path in the form that may be longer than 260 characters. Windows changes
 * nothing in such a path, so names in it stay as they are.
 */
static wchar_t *wide_path(const char *path)
{
	wchar_t *plain = allocate(MAX_WIDE_PATH * sizeof(wchar_t));
	wchar_t *full = allocate((MAX_WIDE_PATH + 8) * sizeof(wchar_t));
	wchar_t *c;
	DWORD len;

	full[0] = 0;
	if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1,
				plain, MAX_WIDE_PATH))
		goto out;
	for (c = plain; *c; c++)
		if (*c == '/')
			*c = '\\';
	/* Joining a folder like C:\ with a name leaves two of them. */
	for (c = plain + 1; plain[0] && *c; c++)
		while (c > plain + 1 && c[0] == '\\' && c[-1] == '\\')
			memmove(c, c + 1, (wcslen(c + 1) + 1) * sizeof(*c));
	if (!wcsncmp(plain, L"\\\\?\\", 4)) {
		wcscpy(full, plain);
	} else if (plain[0] == '\\' && plain[1] == '\\') {
		swprintf(full, MAX_WIDE_PATH, L"\\\\?\\UNC\\%s", plain + 2);
	} else if (plain[0] && plain[1] == ':' && plain[2] == '\\') {
		swprintf(full, MAX_WIDE_PATH, L"\\\\?\\%s", plain);
	} else {
		wcscpy(full, L"\\\\?\\");
		len = GetFullPathNameW(plain, MAX_WIDE_PATH, full + 4, NULL);
		if (!len || len >= MAX_WIDE_PATH)
			full[0] = 0;
	}
out:
	free(plain);
	return full;
}

/* Never returns the path of a device. */
char *f2fs_absolute_path(const char *path)
{
	wchar_t *plain = allocate(MAX_WIDE_PATH * sizeof(wchar_t));
	wchar_t *full = allocate(MAX_WIDE_PATH * sizeof(wchar_t));
	char *result = allocate(MAX_WIDE_PATH * 3);
	DWORD len = 0;

	if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, plain,
				MAX_WIDE_PATH))
		len = GetFullPathNameW(plain, MAX_WIDE_PATH, full, NULL);
	if (f2fs_names_device(path) || !len || len >= MAX_WIDE_PATH ||
			!WideCharToMultiByte(CP_UTF8, 0, full, -1, result,
				MAX_WIDE_PATH * 3, NULL, NULL) ||
			f2fs_names_device(result)) {
		MSG(0, "\tError: %s is not the path of a file or folder.\n",
				path);
		exit(1);
	}
	free(plain);
	free(full);
	return result;
}

/* Only for the files next to the image: always binary, and never inherited */
int open(const char *path, int flags, ...)
{
	wchar_t *wide = wide_path(path);
	DWORD access = (flags & O_WRONLY) ? GENERIC_WRITE :
		(flags & O_RDWR) ? GENERIC_READ | GENERIC_WRITE : GENERIC_READ;
	DWORD create = !(flags & O_CREAT) ? OPEN_EXISTING :
		(flags & O_TRUNC) ? CREATE_ALWAYS : OPEN_ALWAYS;
	HANDLE file = CreateFileW(wide, access, SHARE_ALL, NULL, create,
			FILE_ATTRIBUTE_NORMAL, NULL);

	free(wide);
	if (file == INVALID_HANDLE_VALUE)
		return set_errno(GetLastError());
	if (GetFileType(file) != FILE_TYPE_DISK) {
		CloseHandle(file);
		errno = EACCES;
		return -1;
	}
	return _open_osfhandle((intptr_t)file, _O_BINARY);
}

/*
 * What WSL notes about owners and modes, in extended attributes of NTFS
 */
struct lx_stat {
	LARGE_INTEGER file_id;
	LARGE_INTEGER creation, access, write, change;
	LARGE_INTEGER allocation, end_of_file;
	ULONG attributes, reparse_tag, links;
	ACCESS_MASK effective_access;
	ULONG flags;
#define LX_HAS_UID 1
#define LX_HAS_GID 2
#define LX_HAS_MODE 4
	ULONG uid, gid, mode, major, minor;
};
#define FILE_STAT_LX_CLASS 70

/* FILE_FULL_EA_INFORMATION */
struct full_ea {
	ULONG next_offset;
	UCHAR flags;
	UCHAR name_length;
	USHORT value_length;
	char name[1];
};

NTSTATUS NTAPI NtQueryInformationFile(HANDLE, PIO_STATUS_BLOCK, PVOID, ULONG,
		FILE_INFORMATION_CLASS);
NTSTATUS NTAPI NtSetEaFile(HANDLE, PIO_STATUS_BLOCK, PVOID, ULONG);

/* Links of WSL and of Windows, by their documented structures */
#define TAG_LX_SYMLINK 0xa000001d
#define TAG_LX_FIFO 0x80000024
#define TAG_LX_CHR 0x80000025
#define TAG_LX_BLK 0x80000026
#define TAG_AF_UNIX 0x80000023

struct reparse_data {
	ULONG tag;
	USHORT length;
	USHORT reserved;
	union {
		struct {
			USHORT target_offset, target_length;
			USHORT print_offset, print_length;
			ULONG flags;
			WCHAR path[1];
		} symlink;
		struct {
			USHORT target_offset, target_length;
			USHORT print_offset, print_length;
			WCHAR path[1];
		} junction;
		struct {
			ULONG version;
			char target[1];
		} lx;
		BYTE raw[1];
	};
};
#define REPARSE_HEADER offsetof(struct reparse_data, raw)

static HANDLE open_itself(const char *path, DWORD access)
{
	wchar_t *wide = wide_path(path);
	HANDLE file = CreateFileW(wide, access, SHARE_ALL, NULL, OPEN_EXISTING,
			FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
			NULL);

	free(wide);
	return file;
}

/* The text of a link in the way of Linux. Returns its length, or -1. */
static ssize_t read_link(HANDLE file, char *out, size_t size)
{
	union {
		struct reparse_data data;
		BYTE raw[MAXIMUM_REPARSE_DATA_BUFFER_SIZE];
	} buffer;
	struct reparse_data *data = &buffer.data;
	const BYTE *end;
	const WCHAR *names;
	USHORT offset, length;
	DWORD got;
	int len, i;

	if (!DeviceIoControl(file, FSCTL_GET_REPARSE_POINT, NULL, 0, &buffer,
				sizeof(buffer), &got, NULL))
		return set_errno(GetLastError());
	end = buffer.raw + got;
	errno = EINVAL;
	switch (data->tag) {
	case TAG_LX_SYMLINK:
		len = data->length - (int)sizeof(ULONG);
		if (len <= 0 || (const BYTE *)data->lx.target + len > end ||
				(size_t)len > size)
			return -1;
		memcpy(out, data->lx.target, len);
		return len;
	case IO_REPARSE_TAG_SYMLINK:
		names = data->symlink.path;
		offset = data->symlink.print_offset;
		length = data->symlink.print_length;
		if (!length) {
			offset = data->symlink.target_offset;
			length = data->symlink.target_length;
		}
		break;
	case IO_REPARSE_TAG_MOUNT_POINT:
		names = data->junction.path;
		offset = data->junction.print_offset;
		length = data->junction.print_length;
		if (!length) {
			offset = data->junction.target_offset;
			length = data->junction.target_length;
		}
		break;
	default:
		return -1;
	}
	if ((const BYTE *)names + offset + length > end || !length)
		return -1;
	names += offset / sizeof(WCHAR);
	length /= sizeof(WCHAR);
	if (length > 4 && !wcsncmp(names, L"\\??\\", 4)) {
		names += 4;
		length -= 4;
	}
	len = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, names, length,
			out, (int)size, NULL, NULL);
	if (!len)
		return -1;
	for (i = 0; i < len; i++)
		if (out[i] == '\\')
			out[i] = '/';
	return len;
}

ssize_t readlink(const char *path, char *buf, size_t size)
{
	HANDLE file = open_itself(path, FILE_READ_ATTRIBUTES);
	ssize_t len;

	if (file == INVALID_HANDLE_VALUE)
		return set_errno(GetLastError());
	len = read_link(file, buf, size);
	CloseHandle(file);
	return len;
}

static mode_t mode_of_tag(ULONG tag)
{
	switch (tag) {
	case TAG_LX_FIFO:
		return S_IFIFO;
	case TAG_LX_CHR:
		return S_IFCHR;
	case TAG_LX_BLK:
		return S_IFBLK;
	case TAG_AF_UNIX:
		return S_IFSOCK;
	case TAG_LX_SYMLINK:
	case IO_REPARSE_TAG_SYMLINK:
	case IO_REPARSE_TAG_MOUNT_POINT:
		return S_IFLNK;
	default:
		/* Compressed files, files of OneDrive and so on */
		return 0;
	}
}

int lstat(const char *path, struct stat *st)
{
	HANDLE file = open_itself(path, FILE_READ_ATTRIBUTES | FILE_READ_EA);
	struct lx_stat info = { 0 };
	IO_STATUS_BLOCK status;
	mode_t type = 0;

	if (file == INVALID_HANDLE_VALUE)
		file = open_itself(path, FILE_READ_ATTRIBUTES);
	if (file == INVALID_HANDLE_VALUE)
		return set_errno(GetLastError());
	if (NtQueryInformationFile(file, &status, &info, sizeof(info),
				(FILE_INFORMATION_CLASS)FILE_STAT_LX_CLASS) < 0) {
		/* FAT, or a share */
		BY_HANDLE_FILE_INFORMATION plain;
		FILE_ATTRIBUTE_TAG_INFO tag = { 0 };

		if (!GetFileInformationByHandle(file, &plain)) {
			DWORD error = GetLastError();

			CloseHandle(file);
			return set_errno(error);
		}
		GetFileInformationByHandleEx(file, FileAttributeTagInfo, &tag,
				sizeof(tag));
		info.file_id.LowPart = plain.nFileIndexLow;
		info.file_id.HighPart = plain.nFileIndexHigh;
		info.write.LowPart = plain.ftLastWriteTime.dwLowDateTime;
		info.write.HighPart = plain.ftLastWriteTime.dwHighDateTime;
		info.end_of_file.LowPart = plain.nFileSizeLow;
		info.end_of_file.HighPart = plain.nFileSizeHigh;
		info.attributes = plain.dwFileAttributes;
		info.links = plain.nNumberOfLinks;
		info.reparse_tag = tag.ReparseTag;
		info.flags = 0;
	}

	memset(st, 0, sizeof(*st));
	if (info.attributes & FILE_ATTRIBUTE_REPARSE_POINT)
		type = mode_of_tag(info.reparse_tag);
	if (!type)
		type = info.attributes & FILE_ATTRIBUTE_DIRECTORY ?
			S_IFDIR : S_IFREG;
	st->st_mode = type | (info.flags & LX_HAS_MODE ? info.mode & 07777 :
			type == S_IFLNK ? 0777 : type == S_IFDIR ? 0755 : 0644);
	/* All files are on one volume, as links to others are not followed. */
	st->st_ino = info.file_id.QuadPart;
	/* ReFS has file numbers that do not fit, and gives this one instead. */
	st->st_nlink = info.file_id.QuadPart == -1 ? 1 : info.links;
	st->st_uid = info.flags & LX_HAS_UID ? info.uid : 0;
	st->st_gid = info.flags & LX_HAS_GID ? info.gid : 0;
	st->st_size = info.end_of_file.QuadPart;
	/* From 100 ns since 1601 to seconds since 1970 */
	st->st_mtime = info.write.QuadPart / 10000000 - 11644473600;
	if (type == S_IFLNK) {
		char target[F2FS_MAX_BLKSIZE];
		ssize_t len = read_link(file, target, sizeof(target));

		if (len < 0) {
			CloseHandle(file);
			return -1;
		}
		st->st_size = len;
	}
	CloseHandle(file);
	return 0;
}

int alphasort(const struct dirent **a, const struct dirent **b)
{
	return strcmp((*a)->d_name, (*b)->d_name);
}

int scandir(const char *path, struct dirent ***list,
		int (*filter)(const struct dirent *),
		int (*compare)(const struct dirent **, const struct dirent **))
{
	wchar_t *wide = wide_path(path);
	size_t len = wcslen(wide);
	struct dirent **found = NULL;
	int count = 0, capacity = 0;
	WIN32_FIND_DATAW data;
	HANDLE search;
	DWORD error;

	if (len + 3 > MAX_WIDE_PATH) {
		free(wide);
		errno = ENAMETOOLONG;
		return -1;
	}
	wcscpy(wide + len, len && wide[len - 1] == '\\' ? L"*" : L"\\*");
	search = FindFirstFileExW(wide, FindExInfoBasic, &data,
			FindExSearchNameMatch, NULL, FIND_FIRST_EX_LARGE_FETCH);
	error = GetLastError();
	free(wide);
	if (search == INVALID_HANDLE_VALUE)
		return set_errno(error);

	do {
		char name[F2FS_NAME_LEN + 1];
		char native[MAX_WIDE_NAME * 3 + 1];
		struct dirent *entry;

		if (!WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS,
					data.cFileName, -1, native,
					sizeof(native), NULL, NULL)) {
			MSG(0, "\tError: A name in %s is not valid Unicode\n",
				path);
			goto failed;
		}
		if (name_from_windows(data.cFileName, name) < 0) {
			MSG(0, "\tError: A name in %s is longer than %d bytes "
				"in UTF-8: %s\n", path, F2FS_NAME_LEN, native);
			goto failed;
		}
		/* One block, as the caller frees it at once */
		entry = allocate(sizeof(*entry) + strlen(native) + 1);
		strcpy(entry->d_name, name);
		entry->d_native = (char *)(entry + 1);
		strcpy(entry->d_native, native);
		if (filter && !filter(entry)) {
			free(entry);
			continue;
		}
		if (count == capacity) {
			struct dirent **more;

			capacity = capacity ? capacity * 2 : 64;
			more = allocate(capacity * sizeof(*more));
			if (count)
				memcpy(more, found, count * sizeof(*more));
			free(found);
			found = more;
		}
		found[count++] = entry;
	} while (FindNextFileW(search, &data));
	error = GetLastError();
	if (error != ERROR_NO_MORE_FILES) {
		set_errno(error);
		goto failed;
	}
	FindClose(search);
	if (count && compare)
		qsort(found, count, sizeof(*found),
			(int (*)(const void *, const void *))compare);
	*list = found ? found : allocate(sizeof(*found));
	return count;
failed:
	FindClose(search);
	while (count)
		free(found[--count]);
	free(found);
	return -1;
}

static int not_dots(const struct dirent *entry)
{
	return strcmp(entry->d_name, ".") && strcmp(entry->d_name, "..");
}

/*
 * Looks through a folder for what sload.f2fs could not load, as it would stop
 * in the middle of its work.
 */
int f2fs_check_source(const char *path)
{
	struct dirent **list;
	int count = scandir(path, &list, not_dots, NULL);
	int i, ret = 0;

	if (count < 0) {
		MSG(0, "\tError: Cannot read the folder %s\n", path);
		return -1;
	}
	for (i = 0; i < count; i++) {
		char *full;
		struct stat st;

		if (!ret && asprintf(&full, "%s/%s", path,
					list[i]->d_native) > 0) {
			if (lstat(full, &st) < 0) {
				MSG(0, "\tError: Cannot read what %s is\n", full);
				ret = -1;
			} else if (S_ISDIR(st.st_mode)) {
				ret = f2fs_check_source(full);
			}
			free(full);
		}
		free(list[i]);
	}
	free(list);
	return ret;
}

/*
 * Where dump.f2fs puts files. Names from an image never leave this folder:
 * they are single names, and links on the way are refused.
 */
#define MAX_DUMP_DEPTH 2000	/* as each one also takes space on the stack */

static wchar_t *dump_path;
static int dump_depth;
static bool dump_write_error;
static int dump_errors;

int f2fs_dump_errors(void)
{
	return dump_errors;
}

static int dump_failed(const char *name, const char *why)
{
	MSG(0, "\tError: Cannot dump %s: %s\n", name, why);
	dump_errors++;
	return -1;
}

/* Adds a name to the path. The result says where to cut it off again. */
static size_t dump_add(const char *name)
{
	wchar_t wide[MAX_WIDE_NAME + 1];
	size_t len = wcslen(dump_path);
	int n = safe_name(name, wide);

	if (n <= 0 || len + n + 2 > MAX_WIDE_PATH) {
		dump_failed(name, "The name or the path is too long");
		return 0;
	}
	if (dump_path[len - 1] != '\\')
		wcscat(dump_path, L"\\");
	wcscat(dump_path, wide);
	return len;
}

/* Windows also finds names that differ in upper and lower case. */
static const char *check_existing_name(HANDLE file)
{
	wchar_t *real = allocate((MAX_WIDE_PATH + 8) * sizeof(wchar_t));
	DWORD len = GetFinalPathNameByHandleW(file, real, MAX_WIDE_PATH,
			FILE_NAME_NORMALIZED | VOLUME_NAME_NONE);
	bool same = len && len < MAX_WIDE_PATH &&
		!wcscmp(wcsrchr(real, '\\'), wcsrchr(dump_path, '\\'));

	free(real);
	return same ? NULL : "Another name differs only in upper and lower case";
}

/* Whether something that was there before is what was asked for */
static const char *check_existing(HANDLE file, bool folder)
{
	FILE_ATTRIBUTE_TAG_INFO info;

	if (!GetFileInformationByHandleEx(file, FileAttributeTagInfo, &info,
				sizeof(info)) ||
			(info.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT))
		return "There is a link with this name";
	if (!(info.FileAttributes & FILE_ATTRIBUTE_DIRECTORY) == folder)
		return "There is something else with this name";
	return check_existing_name(file);
}

int f2fs_dump_begin(const char *path)
{
	dump_path = wide_path(path);
	if (!dump_path[0] || (!CreateDirectoryW(dump_path, NULL) &&
				GetLastError() != ERROR_ALREADY_EXISTS)) {
		free(dump_path);
		dump_path = NULL;
		return dump_failed(path, "The folder cannot be created");
	}
	return 0;
}

void f2fs_dump_end(void)
{
	free(dump_path);
	dump_path = NULL;
}

int f2fs_dump_enter(const char *name)
{
	const char *problem = "The folder cannot be created";
	HANDLE folder;
	size_t len;

	if (dump_depth == MAX_DUMP_DEPTH)
		return dump_failed(name, "There are too many folders in folders");
	len = dump_add(name);
	if (!len)
		return -1;
	dump_depth++;
	if (CreateDirectoryW(dump_path, NULL))
		return 0;
	if (GetLastError() == ERROR_ALREADY_EXISTS) {
		folder = CreateFileW(dump_path, FILE_READ_ATTRIBUTES, SHARE_ALL,
				NULL, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS |
				FILE_FLAG_OPEN_REPARSE_POINT, NULL);
		if (folder != INVALID_HANDLE_VALUE) {
			problem = check_existing(folder, true);
			CloseHandle(folder);
			if (!problem)
				return 0;
		}
	}
	dump_path[len] = 0;
	dump_depth--;
	return dump_failed(name, problem);
}

void f2fs_dump_leave(void)
{
	*wcsrchr(dump_path, '\\') = 0;
	dump_depth--;
}

/* Returns the handle of an empty file. */
static HANDLE dump_file(const char *name, DWORD access)
{
	size_t len = dump_add(name);
	const char *problem = "The file cannot be created";
	HANDLE file;

	if (!len)
		return INVALID_HANDLE_VALUE;
	file = CreateFileW(dump_path, access, FILE_SHARE_READ, NULL,
			OPEN_ALWAYS, FILE_FLAG_OPEN_REPARSE_POINT, NULL);
	if (file != INVALID_HANDLE_VALUE) {
		problem = GetLastError() == ERROR_ALREADY_EXISTS ?
			check_existing(file, false) : NULL;
		if (!problem && !SetEndOfFile(file))
			problem = "The file cannot be emptied";
	}
	dump_path[len] = 0;
	if (problem) {
		if (file != INVALID_HANDLE_VALUE)
			CloseHandle(file);
		dump_failed(name, problem);
		return INVALID_HANDLE_VALUE;
	}
	return file;
}

int f2fs_dump_create(const char *name)
{
	HANDLE file = dump_file(name, GENERIC_READ | GENERIC_WRITE);
	DWORD size;

	if (file == INVALID_HANDLE_VALUE)
		return -1;
	/* Holes stay holes where that is possible. */
	DeviceIoControl(file, FSCTL_SET_SPARSE, NULL, 0, NULL, 0, &size, NULL);
	dump_write_error = false;
	return _open_osfhandle((intptr_t)file, _O_BINARY);
}

void f2fs_dump_write(int fd, const void *buf, uint64_t offset, size_t len)
{
	if (pwrite(fd, buf, len, offset) != (ssize_t)len)
		dump_write_error = true;
}

int f2fs_dump_close(const char *name, int fd, uint64_t size)
{
	LARGE_INTEGER end;
	HANDLE file = (HANDLE)_get_osfhandle(fd);
	BOOL done;

	end.QuadPart = size;
	done = SetFilePointerEx(file, end, NULL, FILE_BEGIN) &&
		SetEndOfFile(file);
	_close(fd);
	if (dump_write_error)
		return dump_failed(name, "The data cannot be written");
	return done ? 0 : dump_failed(name, "The size cannot be set");
}

/* Whether the same link is there from an earlier run */
static bool has_link(const char *target, size_t len, const char *name)
{
	size_t cut = dump_add(name);
	char old[PATH_MAX];
	ssize_t old_len = -1;
	HANDLE file;

	if (!cut)
		return false;
	file = CreateFileW(dump_path, FILE_READ_ATTRIBUTES, SHARE_ALL, NULL,
			OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, NULL);
	if (file != INVALID_HANDLE_VALUE) {
		if (!check_existing_name(file))
			old_len = read_link(file, old, sizeof(old));
		CloseHandle(file);
	}
	dump_path[cut] = 0;
	return old_len == (ssize_t)len && !memcmp(old, target, len);
}

/*
 * A link as WSL makes it. Unlike the links of Windows, it keeps every text,
 * needs no special rights, and leads Windows programs nowhere.
 */
int f2fs_dump_symlink(const char *target, size_t len, const char *name)
{
	union {
		struct reparse_data data;
		BYTE raw[MAXIMUM_REPARSE_DATA_BUFFER_SIZE];
	} buffer = { 0 };
	HANDLE file;
	DWORD size;
	BOOL done;

	len = strnlen(target, len);
	if (!len || len > PATH_MAX)
		return dump_failed(name, "The target of the link is not valid");
	if (has_link(target, len, name))
		return 0;
	file = dump_file(name, GENERIC_WRITE | DELETE);
	if (file == INVALID_HANDLE_VALUE)
		return -1;
	buffer.data.tag = TAG_LX_SYMLINK;
	buffer.data.length = (USHORT)(sizeof(ULONG) + len);
	buffer.data.lx.version = 2;
	memcpy(buffer.data.lx.target, target, len);
	done = DeviceIoControl(file, FSCTL_SET_REPARSE_POINT, &buffer,
			(DWORD)(REPARSE_HEADER + buffer.data.length), NULL, 0,
			&size, NULL);
	if (!done) {
		FILE_DISPOSITION_INFO remove = { TRUE };

		SetFileInformationByHandle(file, FileDispositionInfo, &remove,
				sizeof(remove));
	}
	CloseHandle(file);
	return done ? 0 : dump_failed(name, "The filesystem has no such links");
}

/* The attributes that WSL uses with "metadata" in its mount options */
int f2fs_dump_owner(const char *name, uint32_t mode, uint32_t uid, uint32_t gid)
{
	static const char *const names[] = { "$LXUID", "$LXGID", "$LXMOD" };
	const uint32_t values[] = { uid, gid, mode };
	union {
		struct full_ea entry;
		BYTE raw[128];
	} buffer = { 0 };
	struct full_ea *entry = &buffer.entry;
	size_t len = wcslen(dump_path);
	IO_STATUS_BLOCK status;
	ULONG used = 0;
	NTSTATUS ret = -1;
	HANDLE file;
	int i;

	for (i = 0; i < ARRAYSIZE(names); i++) {
		size_t size = strlen(names[i]);

		entry = (struct full_ea *)(buffer.raw + used);
		entry->name_length = (UCHAR)size;
		entry->value_length = sizeof(values[i]);
		memcpy(entry->name, names[i], size + 1);
		memcpy(entry->name + size + 1, &values[i], sizeof(values[i]));
		size += offsetof(struct full_ea, name) + 1 + sizeof(values[i]);
		entry->next_offset = (ULONG)((size + 3) & ~(size_t)3);
		used += entry->next_offset;
	}
	entry->next_offset = 0;

	/* No name: the folder itself */
	if (name && !dump_add(name))
		return -1;
	file = CreateFileW(dump_path, FILE_WRITE_EA, SHARE_ALL, NULL,
			OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS |
			FILE_FLAG_OPEN_REPARSE_POINT, NULL);
	if (name)
		dump_path[len] = 0;
	if (file != INVALID_HANDLE_VALUE) {
		ret = NtSetEaFile(file, &status, &buffer, used);
		CloseHandle(file);
	}
	return ret < 0 ? dump_failed(name ? name : ".",
			"The owner and mode cannot be stored") : 0;
}
