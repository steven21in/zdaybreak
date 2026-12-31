/* The reading view: the page's article alone. Firefox's Readability (reader/Readability.js,
 * Apache-2.0) finds it, reader/view.js shows it over the hidden page. Both run in the page's
 * own process, with no more rights than the page has.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "engine.h"
#include "include/capi/cef_v8_capi.h"

#define FILE_IN(name, path) \
    __asm__(".section .rdata,\"dr\"\n.globl " #name "\n" #name ":\n.incbin \"" path "\"\n.byte 0\n.text\n"); \
    extern const char name[]
FILE_IN(finder_js, "reader/Readability.js");
FILE_IN(view_js, "reader/view.js");

static void post(cef_frame_t *f, cef_process_id_t to, const char *what, int n)
{
    cef_string_t name = wide(what);
    cef_process_message_t *m = cef_process_message_create(&name);
    cef_string_clear(&name);
    if (m) {
        cef_list_value_t *l = m->get_argument_list(m);
        l->set_int(l, 0, n);
        DROP(l);
        f->send_process_message(f, to, m); /* (takes it) */
    }
}

void reader_ask(Tab *t, int way)
{
    cef_frame_t *f = t->browser->get_main_frame(t->browser);
    if (f)
        post(f, PID_RENDERER, "read", way);
    DROP(f);
}

void reader_says(Tab *t, int now)
{
    t->reading = now == 1;
    tell(NULL, "reading %u %d", t->key, now);
}

void reader_gone(Tab *t)
{
    if (t->reading)
        reader_says(t, 0);
}

/* In the page's process. */
int CEF_CALLBACK reader_do(cef_render_process_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_process_id_t from, cef_process_message_t *m)
{
    (void)s, (void)from;
    cef_list_value_t *l = m->get_argument_list(m);
    cef_string_userfree_t what = m->get_name(m);
    int fill = what && what->length && what->str[0] == 'f'; /* ("fill", not "read") */
    if (what)
        cef_string_userfree_free(what);
    if (fill) {
        login_put(f, l);
        DROP(l);
        DROP(m);
        DROP(f);
        DROP(b);
        return 1;
    }
    int way = l ? l->get_int(l, 0) : 0, now = -1;
    size_t size = strlen(finder_js) + strlen(view_js) + 100;
    char *js = malloc(size);
    cef_v8_context_t *c = f->get_v8_context(f);
    if (js && c) {
        cef_v8_value_t *r = NULL;
        cef_v8_exception_t *e = NULL;
        cef_string_t none = { 0 }, code;
        snprintf(js, size, "(()=>{const module=undefined,WAY=%d;%s\n%s\n})()", way, finder_js, view_js);
        code = wide(js);
        if (c->eval(c, &code, &none, 0, &r, &e) && r && r->is_int(r))
            now = r->get_int_value(r);
        cef_string_clear(&code);
        if (e) {
            cef_string_userfree_t t = e->get_message(e);
            cef_string_utf8_t u = { 0 };
            if (t)
                cef_string_utf16_to_utf8(t->str, t->length, &u);
            log_line("reading view: %.200s", u.str ? u.str : "?");
            cef_string_utf8_clear(&u);
            if (t)
                cef_string_userfree_free(t);
        }
        DROP(r);
        DROP(e);
    }
    free(js);
    post(f, PID_BROWSER, "reading", now);
    DROP(c);
    DROP(l);
    DROP(m);
    DROP(f);
    DROP(b);
    return 1;
}
