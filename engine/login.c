/* Names and passwords in pages. login/login.js, in the page's own process, says where such a
 * field is and what someone signed in with; here it is held until that worked, and only then
 * told to the browser, which asks if it should be saved. What the browser fills in goes to
 * the page only while that is still at the site it is for. Only pages themselves, not the
 * frames of other sites within them.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "engine.h"
#include "include/capi/cef_parser_capi.h"
#include "include/capi/cef_v8_capi.h"

__asm__(".section .rdata,\"dr\"\n.globl login_js\nlogin_js:\n.incbin \"login/login.js\"\n.byte 0\n.text\n");
extern const char login_js[];

/* The longest name or password. */
#define LONG 1000
#define WAIT_MS 60000

/* ---- In the page's process ----------------------------------------------------------- */

static cef_v8_handler_t hears;

static cef_v8_value_t *run(cef_v8_context_t *c)
{
    cef_string_t none = { 0 }, code = wide(login_js);
    cef_v8_value_t *f = NULL;
    cef_v8_exception_t *e = NULL;
    if (!c->eval(c, &code, &none, 0, &f, &e))
        log_line("login.js doesn't run");
    cef_string_clear(&code);
    DROP(e);
    return f;
}

/* say(WHAT, ...) in login.js: a message of that name, with the rest in it. */
static int CEF_CALLBACK say(cef_v8_handler_t *s, const cef_string_t *name, cef_v8_value_t *self, size_t n, cef_v8_value_t *const *a, cef_v8_value_t **r, cef_string_t *e)
{
    (void)s, (void)name, (void)r, (void)e;
    cef_v8_context_t *c = cef_v8_context_get_current_context();
    cef_frame_t *f = c ? c->get_frame(c) : NULL;
    cef_string_userfree_t what = n && a[0]->is_string(a[0]) ? a[0]->get_string_value(a[0]) : NULL;
    cef_process_message_t *m = what && f ? cef_process_message_create(what) : NULL;
    if (m) {
        cef_list_value_t *l = m->get_argument_list(m);
        for (size_t i = 1; i < n; i++)
            if (a[i]->is_string(a[i])) {
                cef_string_userfree_t t = a[i]->get_string_value(a[i]);
                if (t && t->length <= LONG)
                    l->set_string(l, i - 1, t);
                if (t)
                    cef_string_userfree_free(t);
            } else
                l->set_int(l, i - 1, a[i]->is_double(a[i]) ? (int)a[i]->get_double_value(a[i]) : a[i]->get_int_value(a[i]));
        DROP(l);
        f->send_process_message(f, PID_BROWSER, m); /* (takes it) */
    }
    if (what)
        cef_string_userfree_free(what);
    for (size_t i = 0; i < n; i++)
        DROP(a[i]);
    DROP(self);
    DROP(f);
    DROP(c);
    return 1;
}

/* A page begins: before any script of its own. */
void CEF_CALLBACK login_watch(cef_render_process_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_v8_context_t *c)
{
    (void)s;
    guard_page_begins(b, f, c);
    if (f->is_main(f)) {
        if (!hears.execute) {
            OURS(hears);
            hears.execute = say;
        }
        cef_v8_value_t *w = run(c);
        cef_string_t name = wide("say");
        cef_v8_value_t *a = cef_v8_value_create_function(&name, &hears);
        if (w && a && w->is_function(w)) {
            /* (Takes the argument, and one hold of the context.) */
            c->base.add_ref(&c->base);
            cef_v8_value_t *r = w->execute_function_with_context(w, c, NULL, 1, &a);
            a = NULL;
            DROP(r);
        }
        cef_string_clear(&name);
        DROP(a);
        DROP(w);
    }
    DROP(c);
    DROP(f);
    DROP(b);
}

/* "fill" from the browser's process: SITE, NAME, PASSWORD. */
void login_put(cef_frame_t *f, cef_list_value_t *l)
{
    cef_v8_context_t *c = f->get_v8_context(f);
    if (!c)
        return;
    if (c->enter(c)) {
        cef_v8_value_t *w = run(c), *put = w && w->is_function(w) ? w->execute_function(w, NULL, 0, NULL) : NULL;
        if (put && put->is_function(put)) {
            cef_v8_value_t *a[3];
            for (int i = 0; i < 3; i++) {
                cef_string_userfree_t t = l->get_string(l, i);
                a[i] = cef_v8_value_create_string(t);
                if (t)
                    cef_string_userfree_free(t);
            }
            cef_v8_value_t *r = put->execute_function(put, NULL, 3, a);
            DROP(r);
        }
        DROP(put);
        DROP(w);
        c->exit(c);
    }
    DROP(c);
}

/* ---- In the browser's process ----------------------------------------------------------- */

/* "https://host", with the port if it isn't the usual one; "" if that isn't a site. */
static void site_of(cef_frame_t *f, char *to, size_t size)
{
    cef_string_userfree_t u = f->get_url(f);
    cef_urlparts_t p = { .size = sizeof p };
    *to = 0;
    if (u && cef_parse_url(u, &p)) {
        cef_string_utf8_t s = { 0 }, h = { 0 }, n = { 0 };
        cef_string_to_utf8(p.scheme.str, p.scheme.length, &s);
        cef_string_to_utf8(p.host.str, p.host.length, &h);
        cef_string_to_utf8(p.port.str, p.port.length, &n);
        if (s.str && h.str && h.length && (!strcmp(s.str, "https") || !strcmp(s.str, "http")) && h.length + 20 < size)
            snprintf(to, size, "%s://%s%s%s", s.str, h.str, n.length ? ":" : "", n.length ? n.str : "");
        cef_string_utf8_clear(&s);
        cef_string_utf8_clear(&h);
        cef_string_utf8_clear(&n);
        cef_string_clear(&p.spec);
        cef_string_clear(&p.scheme);
        cef_string_clear(&p.username);
        cef_string_clear(&p.password);
        cef_string_clear(&p.host);
        cef_string_clear(&p.port);
        cef_string_clear(&p.origin);
        cef_string_clear(&p.path);
        cef_string_clear(&p.query);
        cef_string_clear(&p.fragment);
    }
    if (u)
        cef_string_userfree_free(u);
}

static void forget(char **t)
{
    if (*t)
        SecureZeroMemory(*t, strlen(*t)), free(*t);
    *t = NULL;
}

void login_drop(Tab *t)
{
    forget(&t->login_name);
    forget(&t->login_secret);
    t->login_site[0] = t->login_named[0] = 0;
}

static char *text(cef_list_value_t *l, size_t i)
{
    cef_string_userfree_t s = l->get_string(l, i);
    cef_string_utf8_t u = { 0 };
    if (s) {
        cef_string_to_utf8(s->str, s->length, &u);
        SecureZeroMemory(s->str, s->length * sizeof *s->str);
        cef_string_userfree_free(s);
    }
    char *r = _strdup(u.str ? u.str : "");
    if (u.str)
        SecureZeroMemory(u.str, u.length);
    cef_string_utf8_clear(&u);
    return r;
}

/* What login.js said in the page of `t`. 0: that wasn't it. */
int login_heard(Tab *t, cef_frame_t *f, const char *what, cef_list_value_t *l)
{
    char site[300];
    int is_field = !strcmp(what, "field"), is_tried = !strcmp(what, "tried"), is_name = !strcmp(what, "name");
    if (!is_field && !is_tried && !is_name && strcmp(what, "gone") && strcmp(what, "here"))
        return 0;
    if (!f->is_main(f))
        return 1;
    site_of(f, site, sizeof site);
    if (is_field) {
        int k = *site ? l->get_int(l, 0) : 0;
        tell(NULL, "login %u %d %d %d %d %d %s", t->key, k, l->get_int(l, 1), l->get_int(l, 2), l->get_int(l, 3), l->get_int(l, 4), k ? site : "-");
        return 1;
    }
    /* (Nothing is saved from a private tab.) */
    if (t->secret)
        return 1;
    if (is_tried || is_name) {
        char *from = text(l, 0), *name = text(l, 1);
        int same = *site && !strcmp(from, site);
        free(from);
        if (is_name) {
            /* The password comes on the next page, which may not say whose it is. */
            login_drop(t);
            if (same)
                snprintf(t->login_named, sizeof t->login_named, "%s", site), t->login_name = name, name = NULL;
        } else if (same) {
            char *before = !*name && !strcmp(t->login_named, site) ? t->login_name : NULL;
            if (before)
                forget(&name), name = before, t->login_name = NULL;
            login_drop(t);
            snprintf(t->login_site, sizeof t->login_site, "%s", site);
            t->login_name = name;
            t->login_secret = text(l, 2);
            t->login_when = GetTickCount64();
            name = NULL;
        }
        forget(&name);
        return 1;
    }
    if (!t->login_secret)
        return 1;
    int worked = *what == 'g' || !l->get_int(l, 0);
    if (worked && *t->login_secret && GetTickCount64() - t->login_when < WAIT_MS) {
        /* SITE, then the name and the password with U+2028 between. */
        size_t n = strlen(t->login_name) + strlen(t->login_secret) + 8;
        char *line = malloc(n);
        if (line) {
            snprintf(line, n, "%s\u2028%s", t->login_name, t->login_secret);
            cef_string_t w = wide(line);
            tell(&w, "signed %u %s ", t->key, t->login_site);
            SecureZeroMemory(w.str, w.length * sizeof *w.str);
            cef_string_clear(&w);
            forget(&line);
        }
    }
    login_drop(t);
    return 1;
}

/* "fill K SITE NAME(U+2028)PASSWORD". */
void login_fill(Tab *t, char *rest)
{
    char site[300], *name = strchr(rest, ' '), *secret = name ? strstr(name, "\u2028") : NULL;
    cef_frame_t *f = t->browser->get_main_frame(t->browser);
    if (f && secret) {
        *name++ = 0;
        *secret = 0;
        secret += strlen("\u2028");
        site_of(f, site, sizeof site);
        if (*site && !strcmp(site, rest)) {
            cef_string_t what = wide("fill");
            cef_process_message_t *m = cef_process_message_create(&what);
            cef_string_clear(&what);
            if (m) {
                cef_list_value_t *l = m->get_argument_list(m);
                const char *a[3] = { site, name, secret };
                for (int i = 0; i < 3; i++) {
                    cef_string_t s = wide(a[i]);
                    l->set_string(l, i, &s);
                    SecureZeroMemory(s.str, s.length * sizeof *s.str);
                    cef_string_clear(&s);
                }
                DROP(l);
                f->send_process_message(f, PID_RENDERER, m); /* (takes it) */
            }
        }
        SecureZeroMemory(secret, strlen(secret));
    }
    DROP(f);
}
