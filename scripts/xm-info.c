/* Prints what libopenmpt reads from a module, one fact per line, so two files can be
   compared with diff. Used by scripts/check-libopenmpt.sh. */
#include <libopenmpt/libopenmpt.h>
#include <stdio.h>
#include <stdlib.h>

static void line(const char *what, int index, const char *text) {
    printf("%s %d: %s\n", what, index, text ? text : "(none)");
    openmpt_free_string(text);
}

int main(int argc, char **argv) {
    if (argc != 2) return fprintf(stderr, "usage: xm-info FILE\n"), 2;
    FILE *f = fopen(argv[1], "rb");
    if (!f) return perror(argv[1]), 1;
    static char data[64 << 20];
    size_t size = fread(data, 1, sizeof data, f);
    fclose(f);

    int error = 0;
    openmpt_module *m = openmpt_module_create_from_memory2(data, size, NULL, NULL, NULL, NULL, &error, NULL, NULL);
    if (!m) return fprintf(stderr, "%s: libopenmpt can't load it (error %d)\n", argv[1], error), 1;
    line("title", 0, openmpt_module_get_metadata(m, "title"));
    line("type", 0, openmpt_module_get_metadata(m, "type"));
    printf("channels %d\norders %d\npatterns %d\ninstruments %d\nsamples %d\n",
           openmpt_module_get_num_channels(m), openmpt_module_get_num_orders(m),
           openmpt_module_get_num_patterns(m), openmpt_module_get_num_instruments(m),
           openmpt_module_get_num_samples(m));
    for (int i = 0; i < openmpt_module_get_num_orders(m); i++)
        printf("order %d: %d\n", i, openmpt_module_get_order_pattern(m, i));
    for (int i = 0; i < openmpt_module_get_num_patterns(m); i++)
        printf("pattern %d: %d rows\n", i, openmpt_module_get_pattern_num_rows(m, i));
    for (int i = 0; i < openmpt_module_get_num_instruments(m); i++)
        line("instrument", i, openmpt_module_get_instrument_name(m, i));
    for (int i = 0; i < openmpt_module_get_num_samples(m); i++)
        line("sample", i, openmpt_module_get_sample_name(m, i));
    printf("duration %.3f s\n", openmpt_module_get_duration_seconds(m));
    openmpt_module_destroy(m);
    return 0;
}
