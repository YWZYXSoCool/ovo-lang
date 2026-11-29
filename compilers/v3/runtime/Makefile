CC = clang-18
AR ?= ar
CFLAGS ?= -std=c11 -O2 -Wall -Wextra -Werror

OBJECTS = ovort.o ovo_float.o ovo_string.o ovo_unicode_data.o

# libovort.a: the runtime linked into every compiled ovo program.
# `ovoc build` runs `make -s -C <runtime> CC=<cc>` before linking, so this
# is rebuilt whenever a runtime source changes.
libovort.a: $(OBJECTS)
	rm -f $@
	$(AR) rcs $@ $(OBJECTS)

%.o: %.c ovort.h ovo_unicode.h
	$(CC) $(CFLAGS) -c $< -o $@

clean:
	rm -f $(OBJECTS) libovort.a

.PHONY: clean
