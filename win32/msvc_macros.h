/*
 * msvc_macros.h
 *
 * f2fs_fs.h includes this file after its macros that are GNU statement
 * expressions, to replace them for MSVC.
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License version 2 as
 * published by the Free Software Foundation.
 */
#undef typecheck
#define typecheck(type, x) 1

/* The on-disk byte order is the one of the CPU. */
#undef get_sb
#undef get_newsb
#undef get_cp
#define get_sb(member) ((typeof(sb->member))sb->member)
#define get_newsb(member) ((typeof(new_sb->member))new_sb->member)
#define get_cp(member) ((typeof(cp->member))cp->member)

/*
 * Functions, so that the arguments are evaluated only once. As with GCC, both
 * must have the same type.
 */
#define DEFINE_MIN_MAX(name, type)					\
	static inline type f2fs_min_##name(type x, type y)		\
	{								\
		return x < y ? x : y;					\
	}								\
	static inline type f2fs_max_##name(type x, type y)		\
	{								\
		return x > y ? x : y;					\
	}
DEFINE_MIN_MAX(long, long)
DEFINE_MIN_MAX(u32, u32)
DEFINE_MIN_MAX(u64, u64)
DEFINE_MIN_MAX(double, double)
#undef DEFINE_MIN_MAX

#undef min
#undef max
#define F2FS_SAME_TYPE(x, y)						\
	(sizeof(char[1 - 2 * !_Generic((x), typeof(y): 1, default: 0)]) == 1)
#define F2FS_MIN_MAX(function, x, y)					\
	(F2FS_SAME_TYPE(x, y) ? _Generic((x),				\
		long: f2fs_##function##_long,				\
		u32: f2fs_##function##_u32,				\
		u64: f2fs_##function##_u64,				\
		double: f2fs_##function##_double)(x, y) : 0)
#define min(x, y) F2FS_MIN_MAX(min, x, y)
#define max(x, y) F2FS_MIN_MAX(max, x, y)
