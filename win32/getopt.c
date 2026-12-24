/*
 * getopt.c
 *
 * getopt() and getopt_long() with the behavior of glibc that the tools rely
 * on: options may follow operands, long names may be shortened, and a caller
 * may step optind back.
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License version 2 as
 * published by the Free Software Foundation.
 */
#include <getopt.h>

char *optarg;
int optind = 1, opterr = 1, optopt = '?';

static char *cluster;	/* rest of an argument with several short options */
/* argv[operands_start..operands_end) are operands that were skipped. */
static int operands_start = 1, operands_end = 1;

static int is_operand(const char *arg)
{
	return arg[0] != '-' || !arg[1];
}

static void reverse(char **argv, int from, int to)
{
	while (from < --to) {
		char *arg = argv[from];

		argv[from++] = argv[to];
		argv[to] = arg;
	}
}

/* Move the skipped operands behind the options that were read since. */
static void move_operands(char **argv)
{
	reverse(argv, operands_start, operands_end);
	reverse(argv, operands_end, optind);
	reverse(argv, operands_start, optind);
	operands_start += optind - operands_end;
	operands_end = optind;
}

static int missing_argument(const char *optstring)
{
	return *optstring == ':' ? ':' : '?';
}

static int long_option(int argc, char **argv, const char *optstring,
		const struct option *longopts, int *longindex)
{
	const char *name = argv[optind] + 2;
	size_t len = strcspn(name, "=");
	const struct option *match = NULL;
	int verbose = opterr && *optstring != ':';
	const struct option *opt;

	optind++;
	for (opt = longopts; opt->name; opt++) {
		if (strncmp(opt->name, name, len))
			continue;
		if (strlen(opt->name) == len) {
			match = opt;
			break;
		}
		if (match) {
			if (verbose)
				fprintf(stderr, "%s: option '--%.*s' is ambiguous\n",
						argv[0], (int)len, name);
			optopt = 0;
			return '?';
		}
		match = opt;
	}
	if (!match) {
		if (verbose)
			fprintf(stderr, "%s: unrecognized option '--%s'\n",
					argv[0], name);
		optopt = 0;
		return '?';
	}

	if (name[len] == '=') {
		if (match->has_arg == no_argument) {
			if (verbose)
				fprintf(stderr, "%s: option '--%s' doesn't allow an argument\n",
						argv[0], match->name);
			optopt = match->val;
			return '?';
		}
		optarg = (char *)name + len + 1;
	} else if (match->has_arg == required_argument) {
		if (optind >= argc) {
			if (verbose)
				fprintf(stderr, "%s: option '--%s' requires an argument\n",
						argv[0], match->name);
			optopt = match->val;
			return missing_argument(optstring);
		}
		optarg = argv[optind++];
	}

	if (longindex)
		*longindex = (int)(match - longopts);
	if (match->flag) {
		*match->flag = match->val;
		return 0;
	}
	return match->val;
}

static int short_option(int argc, char **argv, const char *optstring)
{
	int verbose = opterr && *optstring != ':';
	char letter = *cluster++;
	const char *opt = letter == ':' ? NULL : strchr(optstring, letter);

	if (!*cluster)
		optind++;

	if (!opt) {
		if (verbose)
			fprintf(stderr, "%s: invalid option -- '%c'\n",
					argv[0], letter);
		optopt = letter;
		return '?';
	}
	if (opt[1] != ':')
		return letter;

	if (*cluster) {
		optarg = cluster;
		optind++;
	} else if (opt[2] != ':') {
		if (optind >= argc) {
			if (verbose)
				fprintf(stderr, "%s: option requires an argument -- '%c'\n",
						argv[0], letter);
			optopt = letter;
			cluster = NULL;
			return missing_argument(optstring);
		}
		optarg = argv[optind++];
	}
	cluster = NULL;
	return letter;
}

int getopt_long(int argc, char *const args[], const char *optstring,
		const struct option *longopts, int *longindex)
{
	char **argv = (char **)args;

	optarg = NULL;
	if (cluster && *cluster)
		return short_option(argc, argv, optstring);

	/* The caller may have moved optind back over what was skipped. */
	if (operands_end > optind)
		operands_end = optind;
	if (operands_start > optind)
		operands_start = optind;

	if (operands_start == operands_end)
		operands_start = operands_end = optind;
	else if (operands_end != optind)
		move_operands(argv);

	while (optind < argc && is_operand(argv[optind]))
		optind++;
	operands_end = optind;

	if (optind < argc && !strcmp(argv[optind], "--")) {
		optind++;
		if (operands_start == operands_end)
			operands_start = optind;
		else
			move_operands(argv);
		operands_end = optind = argc;
	}
	if (optind >= argc) {
		if (operands_start != operands_end)
			optind = operands_start;
		return -1;
	}

	if (longopts && argv[optind][1] == '-')
		return long_option(argc, argv, optstring, longopts, longindex);
	cluster = argv[optind] + 1;
	return short_option(argc, argv, optstring);
}

int getopt(int argc, char *const argv[], const char *optstring)
{
	return getopt_long(argc, argv, optstring, NULL, NULL);
}
