/* malloc, realloc and free. Small blocks come from the heap (brk), big ones from mmap. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct node {
    int value;
    struct node *next;
};

int main(void)
{
    /* A linked list of 10 000 small blocks. */
    struct node *list = NULL;
    for (int i = 1; i <= 10000; i++) {
        struct node *n = malloc(sizeof *n);
        if (!n) {
            printf("malloc failed at node %d\n", i);
            return 1;
        }
        n->value = i;
        n->next = list;
        list = n;
    }
    long sum = 0;
    while (list) {
        struct node *next = list->next;
        sum += list->value;
        free(list);
        list = next;
    }
    printf("sum of 1..10000 from a linked list: %ld\n", sum);

    /* One big block: 4 MiB. */
    size_t count = 1 << 20;
    int *numbers = malloc(count * sizeof *numbers);
    if (!numbers) {
        printf("cannot get 4 MiB\n");
        return 1;
    }
    for (size_t i = 0; i < count; i++)
        numbers[i] = (int)(i % 7);
    long total = 0;
    for (size_t i = 0; i < count; i++)
        total += numbers[i];
    printf("4 MiB array, sum of i %% 7: %ld\n", total);
    free(numbers);

    /* A string that grows with realloc. */
    char *text = NULL;
    size_t len = 0;
    for (int i = 0; i < 200; i++) {
        text = realloc(text, len + 6);
        memcpy(text + len, "venus", 5);
        len += 5;
        text[len] = 0;
    }
    printf("realloc'ed string: %zu bytes, starts with %.15s\n", strlen(text), text);
    free(text);
    return 0;
}
