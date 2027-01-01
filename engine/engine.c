/* ENGINE.EXE: draws web pages for Zarus OS's browser (apps/browser) with Chromium.
 *
 * The browser is the window: tabs, address bar, on-screen keys. This program has no
 * window. It runs beside the browser (src/user/web.rs starts it and carries the messages
 * between the two), so a crash in here can't take the window down. Chromium comes as
 * CEF's ready-made libcef.dll, used through its C interface, and runs on Wine's DLLs.
 * Chromium starts this same program again for its helpers: one for each site's pages
 * (locked away by src/nt/lock.rs), one for the network, one for storage.
 *
 * Messages are UTF-8 lines, one each; words are separated by a space and the last part
 * may be any text. K is the browser's number for a tab, S one of the two pictures.
 *
 *   from the browser                        from here
 *     new K URL        open a tab            ready               pages can be opened
 *     private K URL    the same, in a store
 *              of its own, in memory only
 *     bare             no private tab is
 *              left: that store goes
 *     find K AGAIN ON TEXT   look for it   found K COUNT AT   this many, that one is shown
 *              (AGAIN: the next one, or
 *              the one before if not ON)
 *     unfind K
 *     get K URL        save this file
 *     file N HOW       0 stop saving it,
 *              1 wait, 2 go on
 *     go K URL                               failed CODE         Chromium didn't start
 *     back K / forward K / reload K          url K URL
 *     stop K / close K                       title K TEXT
 *     show K S W H DPI in picture S          state K LOADING BACK FORWARD
 *     hide K                                 paint S K X Y W H   this part is new
 *     touch K PHASE X Y FINGER               error K CODE URL
 *              0 down 1 moved 2 up 3 dropped  crashed K        its page process ended
 *     side K RIGHT X Y   (guard.c)           side K FREE         a finger moving sideways
 *                                                                 means nothing to the page
 *     look K SIZE X Y    (guard.c)
 *     wheel K X Y UP RIGHT                   open K URL          wants a new tab
 *     key K VK CHAR MODS                     field K ON          a text field has the
 *     focus K ON                                                 caret: keys, please
 *     zoom K PERCENT                         ask N K KIND TEXT   0 tell, 1 yes or no,
 *     answer N YES TEXT                                          2 text, 3 save a file,
 *     pin K ON                                                   4 use the camera
 *     scroll K Y         once it's there  blocked K COUNT     ads and trackers so far
 *                                         blocked K 0         a new page: none so far
 *                                         stopped K N KIND HOST   what they were, before
 *                                                 `blocked`: N so far of this kind (guard.c,
 *                                                 kind_of) from this server
 *     site HOST LEVEL SCRIPTS SECURE      asleep K Y          closed to save memory (was
 *          DARK CAMERA FORGET HIDDEN (guard.c)                scrolled to Y): `new` again
 *                                         insecure K URL      not opened: not encrypted
 *                                         prose K KIND EMPTY X Y W H  the field with the
 *                                                 caret, and where it is (0: unknown): 1
 *                                                 words may be suggested, 2 slips corrected
 *                                                 too, 0 neither (a password, an address)
 *                                            saving N K PERCENT WAITS GOT SIZE NAME   a file:
 *                                                 100 done, -1 stopped; SIZE 0: not known
 *     read K WAY         (reader.c)          reading K NOW       0 the page shows, 1 its article
 *              0 off, 1 light, 2 dark             alone, -1 it has none
 *     paste K TEXT       (menu.c)
 *     fill K SITE NAME(U+2028)PASSWORD    login K KIND X Y W H SITE   the caret is in 1 a name, 2 a
 *              into its fields (login.c)          password, 3 a new one; 0 none of these
 *                                         signed K SITE NAME(U+2028)PASSWORD   that worked
 *     pick K WHAT        (menu.c)            menu K X Y CAN LINK PICTURE WORDS   under a finger
 *                                                 held still (menu.c); CAN: 1 a field, 2 cut,
 *                                                 4 copy, 8 all; - none, + one too long to say
 *                                            copied K TEXT       put it on the clipboard
 *                                                 (U+2028: a new line)
 *                                            from N URL          where that file came from
 *
 * Build: ./build.sh (mingw-w64 and CEF's headers, from NuGet).
 */
#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "engine.h"
#include "include/cef_version.h"
#include "include/capi/cef_command_line_capi.h"
#include "include/capi/cef_request_context_capi.h"
#include "include/capi/cef_values_capi.h"
#include "include/cef_api_hash.h"
#include "mover.h"

/* ---- The kernel's calls (gui::FUNCS, by number) ---------------------------------- */

enum { SCREEN = 9, WEB_SEND = 15, WEB_NEXT = 16, WEB_PIXELS = 17, WEB_SOUND = 21, BUSY = 27, WEB_CHIP = 31 };

static UINT64 lz(int call, UINT64 a, UINT64 b, UINT64 c)
{
    register UINT64 r10 __asm__("r10") = a;
    register UINT64 r8 __asm__("r8") = c;
    UINT64 r = 0xFFFF0100u + call;
    __asm__ volatile("int $0x2e" : "+a"(r), "+r"(r10), "+d"(b), "+r"(r8) : : "rcx", "r9", "r11", "memory", "cc");
    return r;
}

void log_line(const char *f, ...)
{
    char b[400];
    va_list a;
    DWORD put;
    int n = sprintf(b, "[engine] ");
    va_start(a, f);
    n += vsnprintf(b + n, sizeof b - n - 1, f, a);
    va_end(a);
    n = min(n, (int)sizeof b - 2);
    b[n++] = '\n';
    WriteFile(GetStdHandle(STD_ERROR_HANDLE), b, n, &put, NULL);
}

/* ---- Text --------------------------------------------------------------------------- */

cef_string_t wide(const char *s)
{
    cef_string_t d = { 0 };
    cef_string_utf8_to_utf16(s, strlen(s), &d);
    return d;
}

/* Send a message; `text` (may be NULL) goes at the end, without line breaks. */
void tell(const cef_string_t *text, const char *f, ...)
{
    char few[8192], *b = few;
    size_t size = sizeof few;
    cef_string_utf8_t u = { 0 };
    va_list a;
    int n;
    va_start(a, f);
    n = vsnprintf(b, 512, f, a);
    va_end(a);
    if (text && text->str) {
        cef_string_utf16_to_utf8(text->str, text->length, &u);
        size_t all = min(u.length + 520, (64 << 10) - 1);
        char *more = all > size ? malloc(all) : NULL;
        if (more) {
            memcpy(more, few, n);
            b = more;
            size = all;
        }
        for (size_t i = 0; i < u.length && n < (int)size - 1; i++)
            b[n++] = (unsigned char)u.str[i] < ' ' ? ' ' : u.str[i];
        /* (Cut in the middle of a character: without its first bytes.) */
        if (n == (int)size - 1) {
            while (n && (b[n - 1] & 0xC0) == 0x80)
                n--;
            if (n && (b[n - 1] & 0x80))
                n--;
        }
        cef_string_utf8_clear(&u);
    }
    lz(WEB_SEND, (UINT64)b, n, 0);
    if (b != few)
        free(b);
}

/* ---- Objects of ours (engine.h) ------------------------------------------------------ */

void CEF_CALLBACK keep(cef_base_ref_counted_t *s) { (void)s; }
int CEF_CALLBACK never(cef_base_ref_counted_t *s) { (void)s; return 0; }
int CEF_CALLBACK always(cef_base_ref_counted_t *s) { (void)s; return 1; }

static cef_app_t app;
static cef_client_t client;
static cef_render_handler_t render;
static cef_display_handler_t display;
static cef_load_handler_t load;
static cef_life_span_handler_t life;
static cef_request_handler_t request;
static cef_download_handler_t download;
static cef_jsdialog_handler_t dialog;
static cef_dialog_handler_t files;
static cef_context_menu_handler_t menu;
static cef_permission_handler_t permission;
static cef_audio_handler_t audio;
static cef_browser_process_handler_t process;
static cef_render_process_handler_t renderer;
static cef_task_t work;
static cef_find_handler_t find;
cef_request_context_t *secret;

/* ---- Tabs ------------------------------------------------------------------------------ */

#define PICTURES 2

Tab *tabs;
static unsigned opening; /* the key of the tab being made */
static int leaving;
static DWORD *pictures[PICTURES];
/* The tab (its browser's number) in each picture, 0 for none: for threads that mustn't
 * look at the tabs. */
static volatile LONG showing[PICTURES];
static int stride, lines;

static Tab *by_key(unsigned key)
{
    Tab *t = tabs;
    while (t && t->key != key)
        t = t->next;
    return t;
}

Tab *of(cef_browser_t *b)
{
    Tab *t = tabs;
    int id = b->get_identifier(b);
    while (t && t->id != id)
        t = t->next;
    DROP(b);
    return t;
}

/* ---- Drawing --------------------------------------------------------------------------- */

static int dip(int v, double scale) { return max(1, (int)ceil(v / scale - 0.001)); }

static void CEF_CALLBACK view_rect(cef_render_handler_t *s, cef_browser_t *b, cef_rect_t *r)
{
    Tab *t = of(b);
    (void)s;
    *r = t ? (cef_rect_t){ 0, 0, dip(t->w, t->scale), dip(t->h, t->scale) } : (cef_rect_t){ 0, 0, 800, 600 };
}

static int CEF_CALLBACK screen_info(cef_render_handler_t *s, cef_browser_t *b, cef_screen_info_t *i)
{
    Tab *t = of(b);
    (void)s;
    if (!t)
        return 0;
    i->device_scale_factor = (float)t->scale;
    i->depth = 24;
    i->depth_per_component = 8;
    i->is_monochrome = 0;
    /* (Lists open where there is room: in the page's part.) */
    i->rect = (cef_rect_t){ 0, 0, dip(stride, t->scale), dip(lines, t->scale) };
    i->available_rect = (cef_rect_t){ 0, 0, dip(t->w, t->scale), dip(t->h, t->scale) };
    return 1;
}

/* Copy the part x, y, w, h of `from` (its lines `pitch` wide) to the tab's picture. */
static void copy(Tab *t, const DWORD *from, int pitch, int height, int ox, int oy, int x, int y, int w, int h)
{
    int x1 = min(min(x + w, pitch), min(t->w, stride) - ox), y1 = min(min(y + h, height), min(t->h, lines) - oy);
    x = max(x, max(0, -ox));
    y = max(y, max(0, -oy));
    if (x >= x1 || y >= y1)
        return;
    for (int i = y; i < y1; i++)
        memcpy(pictures[t->slot] + (size_t)(i + oy) * stride + x + ox, from + (size_t)i * pitch + x, (x1 - x) * 4);
    tell(NULL, "paint %d %u %d %d %d %d", t->slot, t->key, x + ox, y + oy, x1 - x, y1 - y);
}

static void draw_list(Tab *t)
{
    if (t->list_shown && t->list_px)
        copy(t, t->list_px, t->list_w, t->list_h, (int)(t->list.x * t->scale), (int)(t->list.y * t->scale), 0, 0, t->list_w, t->list_h);
}

static void draw_drops(Tab *t)
{
    int side = drop_side(t);
    for (int i = 0; i < 3; i++) {
        const struct Drop *d = &t->drops[i];
        if (!d->on || d->alpha <= 0)
            continue;
        int ox = (int)(d->x * t->scale), oy = (int)(d->y * t->scale);
        int x0 = max(0, ox), y0 = max(0, oy), x1 = min(ox + side, min(t->w, stride)), y1 = min(oy + side, min(t->h, lines));
        if (x0 >= x1 || y0 >= y1)
            continue;
        for (int y = y0; y < y1; y++)
            for (int x = x0; x < x1; x++) {
                DWORD *p = pictures[t->slot] + (size_t)y * stride + x;
                *p = drop_over(t, d, x - ox, y - oy, *p);
            }
        tell(NULL, "paint %d %u %d %d %d %d", t->slot, t->key, x0, y0, x1 - x0, y1 - y0);
    }
}

static double ms_now(void)
{
    LARGE_INTEGER n, f;
    QueryPerformanceCounter(&n);
    QueryPerformanceFrequency(&f);
    return n.QuadPart * 1000.0 / f.QuadPart;
}

/* A line in the log for every 5 s in which the page moves (scrolling, a video): how many
 * pictures Chromium made, the gaps between them, and what copying them took and how much of the page
 * each one changed. When they come slowly, the kernel adds which threads were busy. */
static void pace(double from, double to, double part)
{
    static double start, last, longest, copying, copied, changed;
    static int n;
    if (from - last > 500) { /* It stood still: count anew. */
        start = from;
        longest = copying = copied = changed = n = 0;
        lz(BUSY, 0, 0, 0);
    } else {
        longest = max(longest, from - last);
        n++;
    }
    copying += to - from;
    changed += part;
    copied = max(copied, to - from);
    last = from;
    if (from - start >= 5000) {
        log_line("pictures: %d in %.1f s, %.1f a second; gaps %.1f ms, longest %.1f; copying %.1f ms, longest %.1f; %.0f%% of the page each",
                 n, (from - start) / 1000, n * 1000 / (from - start), (from - start) / n, longest, copying / (n + 1), copied, changed * 100 / (n + 1));
        lz(BUSY, n < 22 * 5 || longest > 150, 0, 0);
        start = from;
        longest = copying = copied = changed = n = 0;
    }
}

static void CEF_CALLBACK paint(cef_render_handler_t *s, cef_browser_t *b, cef_paint_element_type_t type, size_t n, cef_rect_t const *dirty, const void *px, int w, int h)
{
    Tab *t = of(b);
    (void)s;
#ifdef TRY
    static int many;
    if (many++ < 40)
        log_line("paint at %.1f s %d: %dx%d, %d parts, first %d %d %d %d", GetTickCount() / 1000.0, many, w, h, (int)n, dirty->x, dirty->y, dirty->width, dirty->height);
#endif
    if (!t || t->slot < 0)
        return;
    if (type == PET_POPUP) {
        DWORD *p = realloc(t->list_px, (size_t)w * h * 4);
        if (!p)
            return;
        memcpy(p, px, (size_t)w * h * 4);
        t->list_px = p;
        t->list_w = w;
        t->list_h = h;
    } else {
        double from = ms_now(), part = 0;
        for (size_t i = 0; i < n; i++) {
            part += (double)dirty[i].width * dirty[i].height / max(1.0, (double)w * h);
            copy(t, px, w, h, 0, 0, dirty[i].x, dirty[i].y, dirty[i].width, dirty[i].height);
        }
        pace(from, ms_now(), part);
    }
    draw_drops(t);
    draw_list(t);
}

static void CEF_CALLBACK list_show(cef_render_handler_t *s, cef_browser_t *b, int show)
{
    Tab *t = of(b);
    (void)s;
    if (!t)
        return;
    t->list_shown = show;
    if (!show) {
        free(t->list_px);
        t->list_px = NULL;
        t->host->invalidate(t->host, PET_VIEW);
    }
}

static void CEF_CALLBACK list_size(cef_render_handler_t *s, cef_browser_t *b, const cef_rect_t *r)
{
    Tab *t = of(b);
    (void)s;
    if (t)
        t->list = *r;
}

static void CEF_CALLBACK keyboard(cef_render_handler_t *s, cef_browser_t *b, cef_text_input_mode_t mode)
{
    Tab *t = of(b);
    (void)s;
    if (t)
        tell(NULL, "field %u %d", t->key, mode != CEF_TEXT_INPUT_MODE_NONE);
}

/* ---- Is it prose? ------------------------------------------------------------------------
 *
 * The on-screen keys suggest and correct words, but never in a password box, nor where a
 * name, an address or a code goes. Only a page's own process sees its fields: it says which
 * kind has the caret and whether that is empty, never what is in it. */

/* `node`'s attribute, in small letters ("" without one). */
static void attribute(cef_domnode_t *node, const char *name, char *to, size_t size)
{
    cef_string_t n = wide(name);
    cef_string_userfree_t v = node->get_element_attribute(node, &n);
    size_t k = 0;
    for (; v && k < v->length && k + 1 < size; k++)
        to[k] = v->str[k] >= 'A' && v->str[k] <= 'Z' ? (char)(v->str[k] + 32) : v->str[k] < 128 ? (char)v->str[k] : '?';
    to[k] = 0;
    if (v)
        cef_string_userfree_free(v);
    cef_string_clear(&n);
}

static int prose_kind(cef_domnode_t *node)
{
    static const char *const names[] = { "name", "id", "placeholder", "aria-label", "class" };
    static const char *const secret[] = { "passw", "passcode", "passphrase", "pwd", "user", "login", "email", "e-mail", "otp", "token", "secret", "captcha", "iban", "cvc", "cvv" };
    char v[300];
    if (!node || !node->is_element(node))
        return 0;
    if (node->is_form_control_element(node)) {
        cef_dom_form_control_type_t type = node->get_form_control_element_type(node);
        if (type != DOM_FORM_CONTROL_TYPE_INPUT_TEXT && type != DOM_FORM_CONTROL_TYPE_INPUT_SEARCH && type != DOM_FORM_CONTROL_TYPE_TEXT_AREA)
            return 0;
    } else if (!node->is_editable(node))
        return 0;
    /* What a form fills in by itself is personal: names, cards, codes, old passwords. */
    attribute(node, "autocomplete", v, sizeof v);
    if (*v && strcmp(v, "on") && strcmp(v, "off"))
        return 0;
    attribute(node, "inputmode", v, sizeof v);
    if (*v && strcmp(v, "text") && strcmp(v, "search"))
        return 0;
    /* (A password that is being shown is a plain text field.) */
    for (size_t i = 0; i < sizeof names / sizeof *names; i++) {
        attribute(node, names[i], v, sizeof v);
        for (size_t k = 0; k < sizeof secret / sizeof *secret; k++)
            if (strstr(v, secret[k]))
                return 0;
    }
    attribute(node, "autocorrect", v, sizeof v);
    if (!strcmp(v, "off"))
        return 1;
    attribute(node, "spellcheck", v, sizeof v);
    return strcmp(v, "false") ? 2 : 1;
}

/* In a page's process: another part of the page has the caret (NULL: none). */
static void CEF_CALLBACK focus_moved(cef_render_process_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_domnode_t *node)
{
    int kind = prose_kind(node), empty = 1;
    (void)s;
    if (kind) {
        cef_string_userfree_t v = node->is_form_control_element(node) ? node->get_value(node) : node->get_element_inner_text(node);
        for (size_t i = 0; v && i < v->length; i++)
            empty &= v->str[i] == ' ' || v->str[i] == '\n' || v->str[i] == '\r' || v->str[i] == 0xFEFF || v->str[i] == 0x200B;
        if (v)
            cef_string_userfree_free(v);
    }
    cef_string_t name = wide("prose");
    cef_process_message_t *m = cef_process_message_create(&name);
    cef_string_clear(&name);
    if (m) {
        cef_list_value_t *l = m->get_argument_list(m);
        l->set_int(l, 0, kind);
        l->set_int(l, 1, empty);
        /* (Where it is: known in the page itself, not in a frame within it.) */
        cef_rect_t r = { 0, 0, 0, 0 };
        if (kind && f->is_main(f))
            r = node->get_element_bounds(node);
        l->set_int(l, 2, r.x);
        l->set_int(l, 3, r.y);
        l->set_int(l, 4, r.width);
        l->set_int(l, 5, r.height);
        DROP(l);
        f->send_process_message(f, PID_BROWSER, m); /* (takes it) */
    }
    DROP(node);
    DROP(f);
    DROP(b);
}

static int CEF_CALLBACK page_says(cef_client_t *s, cef_browser_t *b, cef_frame_t *f, cef_process_id_t from, cef_process_message_t *m)
{
    Tab *t = of(b);
    cef_list_value_t *l = m->get_argument_list(m);
    (void)s, (void)from;
    cef_string_userfree_t name = m->get_name(m);
    char what[16] = "";
    for (size_t i = 0; name && i < name->length && i < sizeof what - 1; i++)
        what[i] = (char)name->str[i];
    if (name)
        cef_string_userfree_free(name);
    if (t && l && !strcmp(what, "reading"))
        reader_says(t, l->get_int(l, 0));
    else if (t && l && !login_heard(t, f, what, l))
        tell(NULL, "prose %u %d %d %d %d %d %d", t->key, l->get_int(l, 0), l->get_int(l, 1) != 0,
             l->get_int(l, 2), l->get_int(l, 3), l->get_int(l, 4), l->get_int(l, 5));
    DROP(l);
    DROP(m);
    DROP(f);
    return 1;
}

/* ---- What the page is doing -------------------------------------------------------------- */

static void CEF_CALLBACK address(cef_display_handler_t *s, cef_browser_t *b, cef_frame_t *f, const cef_string_t *url)
{
    Tab *t = of(b);
    (void)s;
    if (t && f->is_main(f))
        tell(url, "url %u ", t->key);
    DROP(f);
}

static void CEF_CALLBACK title(cef_display_handler_t *s, cef_browser_t *b, const cef_string_t *text)
{
    Tab *t = of(b);
    (void)s;
    if (t)
        tell(text, "title %u ", t->key);
}

static void CEF_CALLBACK state(cef_load_handler_t *s, cef_browser_t *b, int loading, int back, int forward)
{
    Tab *t = of(b);
    (void)s;
    if (t)
        t->loading = loading;
    if (t)
        tell(NULL, "state %u %d %d %d", t->key, !!loading, !!back, !!forward);
}

static void CEF_CALLBACK load_start(cef_load_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_transition_type_t how)
{
    Tab *t = of(b);
    (void)s, (void)how;
    if (t && f->is_main(f))
        tell(NULL, "prose %u 0 0", t->key), tell(NULL, "login %u 0 0 0 0 0 -", t->key), reader_gone(t);
    if (t)
        guard_loading(t, f);
    DROP(f);
}

static void CEF_CALLBACK load_end(cef_load_handler_t *s, cef_browser_t *b, cef_frame_t *f, int status)
{
    Tab *t = of(b);
    (void)s, (void)status;
    if (t && f->is_main(f))
        guard_loaded(t);
    DROP(f);
}

static void CEF_CALLBACK scrolled(cef_render_handler_t *s, cef_browser_t *b, double x, double y)
{
    Tab *t = of(b);
    (void)s, (void)x;
    if (t)
        t->scroll = (int)(y / t->scale); /* (It comes in the screen's pixels.) */
}

static void CEF_CALLBACK found(cef_find_handler_t *s, cef_browser_t *b, int id, int count, const cef_rect_t *where, int at, int final)
{
    Tab *t = of(b);
    (void)s, (void)id;
    if (!t)
        return;
    tell(NULL, "found %u %d %d", t->key, count, at);
    if (final && at > 0 && t->seek) {
        guard_seek(t, where->x + where->width / 2, where->y, where->height);
        t->seek = NULL;
    }
}

/* A page's video (or the page itself) takes the whole tab, or gives it back: the browser
 * gives it the whole screen. */
static void CEF_CALLBACK full(cef_display_handler_t *s, cef_browser_t *b, int on)
{
    Tab *t = of(b);
    (void)s;
    if (t)
        tell(NULL, "full %u %d", t->key, on);
}

/* What pages write for their makers stays out of the log, except our own words (youtube.h). */
static int CEF_CALLBACK console(cef_display_handler_t *s, cef_browser_t *b, cef_log_severity_t level, const cef_string_t *text, const cef_string_t *source, int line)
{
    static const char ours[] = "zarus-video ";
    cef_string_utf8_t u = { 0 };
    (void)s, (void)level, (void)source, (void)line;
    cef_string_to_utf8(text->str, text->length, &u);
    if (u.str && !strncmp(u.str, ours, sizeof ours - 1) && u.length < 200)
        log_line("video: %s", u.str + sizeof ours - 1);
    cef_string_utf8_clear(&u);
    DROP(b);
    return 1;
}

/* ---- Sound ------------------------------------------------------------------------------
 * Chromium finds no sound card here, and a video doesn't play without one. Its switches
 * give it a pretend one: disable-audio-output has it only keep the time, and
 * enable-exclusive-audio takes the card's qualities as given (48 kHz, two channels)
 * instead of asking it; without ChromeWideEchoCancellation there is no second way to it.
 * What a tab plays comes to us, and goes to the kernel's mixer. */

/* 40 ms: Chromium collects the sound at this pace, and leaves a round out when it is later
 * than one. At 10 ms a busy moment (a page loading) lost an eighth of the sound. */
#define SOUND_FRAMES 1920

static int on_screen(int id)
{
    for (int i = 0; i < PICTURES; i++)
        if (showing[i] == id)
            return 1;
    return 0;
}

/* The tabs' sound, by the key's last bits: Chromium's number for the tab, and whether the
 * person closed it. Closing takes a busy page seconds; its sound mustn't go on until then. */
static struct Voice {
    unsigned key;
    volatile int id, closed;
} voices[64];
#define VOICE(key) (&voices[(key) % 64])

/* On the thread that hears the browser, before the busy main thread gets to it. */
static void hush(unsigned key)
{
    struct Voice *v = VOICE(key);
    if (v->key == key && v->id) {
        v->closed = 1;
        lz(WEB_SOUND, 1, 0, (UINT32)v->id);
    }
}

static int hushed(int id)
{
    for (int i = 0; i < 64; i++)
        if (voices[i].id == id)
            return voices[i].closed;
    return 0;
}

/* Asked when a page starts to play sound: 1, we take it, like this. */
static int CEF_CALLBACK plays(cef_audio_handler_t *s, cef_browser_t *b, cef_audio_parameters_t *p)
{
    Tab *t = of(b);
    (void)s;
    if (t)
        t->sound = 1;
    if (t && t->closing)
        return 0;
    if (t) {
        struct Voice *v = VOICE(t->key);
        v->closed = 0;
        v->key = t->key;
        v->id = t->id;
    }
    p->channel_layout = CEF_CHANNEL_LAYOUT_STEREO;
    p->sample_rate = 48000;
    p->frames_per_buffer = SOUND_FRAMES;
    return 1;
}

/* On a thread of its own, which mustn't look at the tabs. */
static void CEF_CALLBACK sound_comes(cef_audio_handler_t *s, cef_browser_t *b, const float **data, int frames, int64_t when)
{
    short out[SOUND_FRAMES * 2];
    static __thread int urgent;
    int id = b->get_identifier(b);
    (void)s, (void)when;
    if (!urgent) /* (Chromium marks its own sound threads, but not this one.) */
        urgent = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    DROP(b);
    if (hushed(id))
        return;
    for (int at = 0; at < frames;) {
        int n = min(frames - at, SOUND_FRAMES);
        for (int i = 0; i < n * 2; i++) {
            float v = data[i & 1][at + i / 2] * 32767.0f;
            out[i] = v >= 32767.0f ? 32767 : v <= -32768.0f ? -32768 : (short)v;
        }
        lz(WEB_SOUND, (UINT64)out, n, (UINT32)id | (UINT64)(on_screen(id)) << 32);
        at += n;
    }
}

static void CEF_CALLBACK sound_ends(cef_audio_handler_t *s, cef_browser_t *b)
{
    (void)s;
    lz(WEB_SOUND, 0, 0, (UINT32)b->get_identifier(b));
    DROP(b);
}

static void CEF_CALLBACK sound_fails(cef_audio_handler_t *s, cef_browser_t *b, const cef_string_t *why)
{
    cef_string_utf8_t u = { 0 };
    (void)s;
    cef_string_utf16_to_utf8(why->str, why->length, &u);
    log_line("sound: %s", u.str ? u.str : "?");
    cef_string_utf8_clear(&u);
    DROP(b);
}

/* A page is about to open (1: it may not). */
static int CEF_CALLBACK may_open(cef_request_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_request_t *q, int gesture, int redirect)
{
    Tab *t = of(b);
    int no = 0;
    (void)s, (void)gesture, (void)redirect;
    if (t && f->is_main(f)) {
        cef_string_userfree_t url = q->get_url(q);
        no = guard_page(t, url);
        if (url)
            cef_string_userfree_free(url);
    }
    DROP(f);
    DROP(q);
    return no;
}

static cef_resource_request_handler_t *CEF_CALLBACK requests(cef_request_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_request_t *q, int navigation, int save, const cef_string_t *from, int *no)
{
    (void)s, (void)navigation, (void)save, (void)from, (void)no;
    DROP(b);
    DROP(f);
    DROP(q);
    return &guard_requests;
}

static void CEF_CALLBACK load_error(cef_load_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_errorcode_t code, const cef_string_t *text, const cef_string_t *url)
{
    Tab *t = of(b);
    (void)s;
    (void)text;
    /* (Stopped, or turned into a download: not a failure.) */
    if (t && f->is_main(f) && code != ERR_ABORTED)
        tell(url, "error %u %d ", t->key, code);
    DROP(f);
}

static void CEF_CALLBACK process_gone(cef_request_handler_t *s, cef_browser_t *b, cef_termination_status_t status, int code, const cef_string_t *text)
{
    Tab *t = of(b);
    (void)s;
    (void)text;
    log_line("a page process ended: status %d, code %#x", status, code);
    if (t)
        tell(NULL, "crashed %u", t->key);
}

static int CEF_CALLBACK new_window(cef_life_span_handler_t *s, cef_browser_t *b, cef_frame_t *f, int popup, const cef_string_t *url, const cef_string_t *name, cef_window_open_disposition_t how, int gesture,
                                   const cef_popup_features_t *features, cef_window_info_t *info, cef_client_t **c, cef_browser_settings_t *settings, cef_dictionary_value_t **extra, int *no_script)
{
    Tab *t = of(b);
    (void)s, (void)popup, (void)name, (void)how, (void)features, (void)info, (void)settings, (void)extra, (void)no_script;
    /* As a tab, and only when the person tapped something. */
    if (t && gesture)
        tell(url, "open %u ", t->key);
    DROP(f);
    if (c)
        DROP(*c);
    return 1;
}

static void CEF_CALLBACK created(cef_life_span_handler_t *s, cef_browser_t *b)
{
    Tab *t = by_key(opening);
    (void)s;
    if (!t || t->browser) {
        DROP(b);
        return;
    }
    t->id = b->get_identifier(b);
    t->browser = b;
    t->host = b->get_host(b);
    guard_opened(t);
}

static void CEF_CALLBACK closed(cef_life_span_handler_t *s, cef_browser_t *b)
{
    Tab *t = of(b);
    (void)s;
    if (t) {
        Tab **at = &tabs;
        while (*at != t)
            at = &(*at)->next;
        *at = t->next;
        guard_closed(t);
        DROP(t->host);
        DROP(t->browser);
        free(t->list_px);
        free(t->chosen);
        login_drop(t);
        free(t);
    }
    if (leaving && !tabs)
        cef_quit_message_loop();
}

/* ---- Questions to the person ----------------------------------------------------------- */

enum { TELL, YES_NO, TEXT, SAVE, CAMERA };

typedef struct Question {
    struct Question *next;
    unsigned n;
    cef_jsdialog_callback_t *dialog;
    cef_before_download_callback_t *save;
    cef_media_access_callback_t *camera;
    unsigned wanted;
    char name[200];
} Question;

static Question *questions;
static unsigned asked;

static Question *ask(Tab *t, int kind, const cef_string_t *text)
{
    Question *q = calloc(1, sizeof *q);
    if (!q)
        return NULL;
    q->n = ++asked;
    q->next = questions;
    questions = q;
    tell(text, "ask %u %u %d ", q->n, t->key, kind);
    return q;
}

static void answer(unsigned n, int yes, const char *text)
{
    Question **at = &questions, *q;
    while (*at && (*at)->n != n)
        at = &(*at)->next;
    if (!(q = *at))
        return;
    *at = q->next;
    if (q->dialog) {
        cef_string_t s = wide(text);
        q->dialog->cont(q->dialog, yes, &s);
        cef_string_clear(&s);
        DROP(q->dialog);
    }
    if (q->camera) {
        if (yes)
            q->camera->cont(q->camera, q->wanted);
        else
            q->camera->cancel(q->camera);
        DROP(q->camera);
    }
    if (q->save) {
        /* (Let go without an answer: the download is dropped.) */
        if (yes) {
            char path[260];
            cef_string_t s;
            CreateDirectoryA("C:\\Downloads", NULL);
            snprintf(path, sizeof path, "C:\\Downloads\\%s", q->name);
            s = wide(path);
            q->save->cont(q->save, &s, 0);
            cef_string_clear(&s);
        }
        DROP(q->save);
    }
    free(q);
}

static int CEF_CALLBACK page_dialog(cef_jsdialog_handler_t *s, cef_browser_t *b, const cef_string_t *origin, cef_jsdialog_type_t type, const cef_string_t *text, const cef_string_t *start, cef_jsdialog_callback_t *cb,
                                    int *suppress)
{
    Tab *t = of(b);
    Question *q;
    (void)s, (void)origin, (void)start, (void)suppress;
    if (!t || !(q = ask(t, type == JSDIALOGTYPE_ALERT ? TELL : type == JSDIALOGTYPE_CONFIRM ? YES_NO : TEXT, text))) {
        DROP(cb);
        return 0;
    }
    q->dialog = cb;
    return 1;
}

static int CEF_CALLBACK want_camera(cef_permission_handler_t *s, cef_browser_t *b, cef_frame_t *f, const cef_string_t *from, unsigned wanted, cef_media_access_callback_t *cb)
{
    Tab *t = of(b);
    int may = t ? guard_camera(t) : 2;
    Question *q;
    (void)s;
    DROP(f);
    if (!may && (q = ask(t, CAMERA, from))) {
        q->camera = cb;
        q->wanted = wanted;
        return 1;
    }
    if (may == 1)
        cb->cont(cb, wanted);
    else
        cb->cancel(cb);
    DROP(cb);
    return 1;
}

/* Everything else a page can ask leave for (messages, place, ...): no. */
static int CEF_CALLBACK want_more(cef_permission_handler_t *s, cef_browser_t *b, uint64_t n, const cef_string_t *from, unsigned wanted, cef_permission_prompt_callback_t *cb)
{
    (void)s, (void)n, (void)from, (void)wanted;
    DROP(b);
    cb->cont(cb, CEF_PERMISSION_RESULT_DENY);
    DROP(cb);
    return 1;
}

/* "Leave this page?": yes, always. Pages use it to keep people. */
static int CEF_CALLBACK leave_dialog(cef_jsdialog_handler_t *s, cef_browser_t *b, const cef_string_t *text, int reload, cef_jsdialog_callback_t *cb)
{
    (void)s, (void)text, (void)reload;
    DROP(b);
    cb->cont(cb, 1, NULL);
    DROP(cb);
    return 1;
}

/* A page wants a file from the person: there is no picker for it yet, so none is chosen. */
static int CEF_CALLBACK choose_file(cef_dialog_handler_t *s, cef_browser_t *b, cef_file_dialog_mode_t mode, const cef_string_t *title_, const cef_string_t *path, cef_string_list_t f, cef_string_list_t e, cef_string_list_t d,
                                    cef_file_dialog_callback_t *cb)
{
    (void)s, (void)mode, (void)title_, (void)path, (void)f, (void)e, (void)d;
    DROP(b);
    cb->cancel(cb);
    DROP(cb);
    return 1;
}

static int CEF_CALLBACK may_save(cef_download_handler_t *s, cef_browser_t *b, const cef_string_t *url, const cef_string_t *method)
{
    (void)s, (void)url, (void)method;
    DROP(b);
    return 1; /* save_file asks */
}

static int CEF_CALLBACK save_file(cef_download_handler_t *s, cef_browser_t *b, cef_download_item_t *item, const cef_string_t *name, cef_before_download_callback_t *cb)
{
    Tab *t = of(b);
    (void)s;
    if (t) {
        cef_string_userfree_t url = item->get_original_url(item);
        tell(url, "from %u ", item->get_id(item));
        if (url)
            cef_string_userfree_free(url);
    }
    Question *q = t ? ask(t, SAVE, name) : NULL;
    DROP(item);
    if (!q) {
        DROP(cb);
        return 0;
    }
    q->save = cb;
    /* The name Chromium made safe, once more without anything that names a folder. */
    cef_string_utf8_t u = { 0 };
    cef_string_utf16_to_utf8(name->str, name->length, &u);
    size_t n = 0;
    for (size_t i = 0; i < u.length && n < sizeof q->name - 1; i++)
        q->name[n++] = (unsigned char)u.str[i] < ' ' || strchr("\\/:*?\"<>|", u.str[i]) ? '_' : u.str[i];
    if (!n || q->name[0] == '.')
        strcpy(q->name, "download");
    cef_string_utf8_clear(&u);
    return 1;
}

/* The files being saved: how Chromium is told to stop or wait. */
typedef struct Saving {
    struct Saving *next;
    unsigned id;
    cef_download_item_callback_t *cb;
} Saving;

static Saving *savings;

static void file_how(unsigned id, int how)
{
    for (Saving *s = savings; s; s = s->next)
        if (s->id == id) {
            cef_download_item_callback_t *cb = s->cb;
            cb->base.add_ref(&cb->base); /* (Chromium may answer at once, and `s` be gone.) */
            if (how == 0)
                cb->cancel(cb);
            else if (how == 1)
                cb->pause(cb);
            else
                cb->resume(cb);
            DROP(cb);
            return;
        }
}

static void CEF_CALLBACK save_state(cef_download_handler_t *s, cef_browser_t *b, cef_download_item_t *item, cef_download_item_callback_t *cb)
{
    Tab *t = of(b);
    unsigned id = item->get_id(item);
    (void)s;
    int done = item->is_complete(item), stopped = item->is_canceled(item) || item->is_interrupted(item);
    Saving **at = &savings;
    while (*at && (*at)->id != id)
        at = &(*at)->next;
    int known = *at != NULL;
    if (done || stopped) {
        Saving *o = *at;
        if (o) {
            *at = o->next;
            DROP(o->cb);
            free(o);
        }
        DROP(cb);
    } else if (*at) {
        DROP((*at)->cb);
        (*at)->cb = cb;
    } else {
        Saving *o = calloc(1, sizeof *o);
        if (o) {
            o->id = id;
            o->cb = cb;
            o->next = savings;
            savings = o;
        } else
            DROP(cb);
    }
    cef_string_userfree_t path = item->get_full_path(item);
    if (stopped && known && !(path && path->length)) {
        /* (Chromium forgets the path of one that was told to stop.) */
        tell(NULL, "saving %u %u -1 0 %lld %lld -", id, t ? t->key : 0, (long long)item->get_received_bytes(item), (long long)max(0, item->get_total_bytes(item)));
    } else if (path && path->length) {
        const char16_t *name = path->str + path->length;
        while (name > path->str && name[-1] != '\\')
            name--;
        cef_string_t part = { (char16_t *)name, path->str + path->length - name, NULL };
        tell(&part, "saving %u %u %d %d %lld %lld ", id, t ? t->key : 0, done ? 100 : stopped ? -1 : max(0, min(99, item->get_percent_complete(item))), !!item->is_paused(item),
             (long long)item->get_received_bytes(item), (long long)max(0, item->get_total_bytes(item)));
    }
    if (item->is_interrupted(item))
        log_line("saving a file stopped: reason %d", item->get_interrupt_reason(item));
    if (path)
        cef_string_userfree_free(path);
    DROP(item);
}

/* ---- Messages from the browser ------------------------------------------------------------ */

static void settings(cef_request_context_t *c);

/* The private tabs share a store that is only in memory, and goes with the last of them. */
static cef_request_context_t *secret_store(void)
{
    if (!secret) {
        cef_request_context_settings_t s = { .size = sizeof s };
        secret = cef_request_context_create_context(&s, &guard_context);
        if (secret) {
            settings(secret);
            guard_rules_for(secret);
        }
    }
    return secret;
}

static void open_tab(unsigned key, const char *url, int private)
{
    cef_request_context_t *store = private ? secret_store() : NULL;
    if (private && !store) { /* (Never in the store that is kept.) */
        log_line("a private tab couldn't be opened");
        tell(NULL, "crashed %u", key);
        return;
    }
    Tab *t = calloc(1, sizeof *t);
    if (!t)
        return;
    t->key = key;
    t->secret = private;
    t->slot = -1;
    t->w = stride;
    t->h = lines;
    t->scale = 1;
    t->next = tabs;
    tabs = t;
    cef_window_info_t wi = { .size = sizeof wi, .windowless_rendering_enabled = 1, .runtime_style = CEF_RUNTIME_STYLE_ALLOY };
    cef_browser_settings_t bs = { .size = sizeof bs, .windowless_frame_rate = 60, .background_color = 0xFFFFFFFF };
    cef_string_t u = wide(url);
    opening = key;
    if (store) /* (The call takes it.) */
        store->base.base.add_ref(&store->base.base);
    cef_browser_t *b = cef_browser_host_create_browser_sync(&wi, &client, &u, &bs, guard_extra(url), store);
    cef_string_clear(&u);
    if (!t->browser) {
        log_line("a tab couldn't be opened");
        tabs = t->next;
        free(t);
        tell(NULL, "crashed %u", key);
    } else {
        t->host->was_hidden(t->host, 1);
        guard_hidden(t);
    }
    DROP(b);
}

static void go(Tab *t, const char *url)
{
    cef_frame_t *f = t->browser->get_main_frame(t->browser);
    if (f) {
        cef_string_t u = wide(url);
        f->load_url(f, &u);
        cef_string_clear(&u);
        DROP(f);
    }
}

static void hide(Tab *t)
{
    if (t->slot >= 0) {
        InterlockedExchange(&showing[t->slot], 0);
        t->slot = -1;
        t->host->set_focus(t->host, 0);
        t->host->was_hidden(t->host, 1);
        guard_hidden(t);
    }
}

static void show(Tab *t, int slot, int w, int h, int dpi)
{
    if (slot < 0 || slot >= PICTURES || w < 1 || h < 1 || dpi < 48)
        return;
    for (Tab *o = tabs; o; o = o->next)
        if (o != t && o->slot == slot)
            hide(o);
    int was = t->slot;
    if (was >= 0)
        InterlockedExchange(&showing[was], 0);
    InterlockedExchange(&showing[slot], t->id);
    double scale = dpi / 96.0;
    int sized = t->w != w || t->h != h || t->scale != scale;
    t->slot = slot;
    t->w = w;
    t->h = h;
    if (t->scale != scale) {
        t->scale = scale;
        t->host->notify_screen_info_changed(t->host);
    }
    if (was < 0) {
        guard_shown(t);
        t->host->was_hidden(t->host, 0);
    }
    if (sized)
        t->host->was_resized(t->host);
    if (was != slot)
        t->host->invalidate(t->host, PET_VIEW);
}

static void touch(Tab *t, int phase, int x, int y, int finger)
{
    static const cef_touch_event_type_t type[] = { CEF_TET_PRESSED, CEF_TET_MOVED, CEF_TET_RELEASED, CEF_TET_CANCELLED };
    if (phase < 0 || phase > 3)
        return;
    cef_touch_event_t e = { .id = finger, .x = (float)(x / t->scale), .y = (float)(y / t->scale), .radius_x = 8, .radius_y = 8, .pressure = phase < 2 ? 1 : 0, .type = type[phase], .pointer_type = CEF_POINTER_TYPE_TOUCH };
    t->host->send_touch_event(t->host, &e);
}

/* The mouse: moved (0), pressed (1), let go (2), gone from the page (3); 4 the right button. */
static void mouse(Tab *t, int phase, int x, int y)
{
    if (phase == 4) {
        cef_mouse_event_t r = { (int)(x / t->scale), (int)(y / t->scale), EVENTFLAG_RIGHT_MOUSE_BUTTON };
        t->host->send_mouse_click_event(t->host, &r, MBT_RIGHT, 0, 1);
        r.modifiers = 0;
        t->host->send_mouse_click_event(t->host, &r, MBT_RIGHT, 1, 1);
        return;
    }
    if (phase == 1) {
        ULONGLONG now = GetTickCount64();
        int again = now - t->clicked < GetDoubleClickTime() && abs(x - t->click_x) < 8 && abs(y - t->click_y) < 8;
        t->clicks = again && t->clicks < 3 ? t->clicks + 1 : 1;
        t->clicked = now;
        t->click_x = x;
        t->click_y = y;
        t->held = 1;
    }
    cef_mouse_event_t e = { (int)(x / t->scale), (int)(y / t->scale), t->held ? EVENTFLAG_LEFT_MOUSE_BUTTON : 0 };
    if (phase == 1) { /* (It may have come here unseen: what shows only under the mouse shows now.) */
        cef_mouse_event_t to = { e.x, e.y, 0 };
        t->host->send_mouse_move_event(t->host, &to, 0);
    }
    if (phase == 1 || phase == 2)
        t->host->send_mouse_click_event(t->host, &e, MBT_LEFT, phase == 2, t->clicks);
    else
        t->host->send_mouse_move_event(t->host, &e, phase == 3);
    if (phase == 2)
        t->held = 0;
}

static void key(Tab *t, int vk, unsigned ch, unsigned mods)
{
    cef_key_event_t e = { .size = sizeof e, .windows_key_code = vk, .modifiers = mods };
    t->typed |= ch >= ' ';
    if (vk) {
        e.type = KEYEVENT_RAWKEYDOWN;
        e.native_key_code = 1 | (int)MapVirtualKeyA(vk, 0) << 16;
        t->host->send_key_event(t->host, &e);
    }
    if (ch) {
        cef_key_event_t c = e;
        c.type = KEYEVENT_CHAR;
        /* (Beyond the first 65,536 characters: in two halves.) */
        WCHAR part[2] = { ch, 0 };
        if (ch > 0xFFFF) {
            part[0] = 0xD800 + ((ch - 0x10000) >> 10);
            part[1] = 0xDC00 + (ch & 0x3FF);
        }
        for (int i = 0; i < 2 && part[i]; i++) {
            c.windows_key_code = c.character = c.unmodified_character = part[i];
            t->host->send_key_event(t->host, &c);
        }
    }
    if (vk) {
        e.type = KEYEVENT_KEYUP;
        e.native_key_code |= (int)0xC0000000;
        t->host->send_key_event(t->host, &e);
    }
}

static void leave(void)
{
    leaving = 1;
    if (!tabs)
        cef_quit_message_loop();
    guard_close_all();
}

static void obey(char *m)
{
    char name[16];
    unsigned k = 0;
    int at = 0, a = 0, b = 0, c = 0, d = 0;
    if (!strncmp(m, "site ", 5)) {
        guard_rules(m + 5);
        return;
    }
    if (!strcmp(m, "bare")) {
        if (secret)
            secret->base.base.release(&secret->base.base);
        secret = NULL;
        return;
    }
    if (sscanf(m, "%15s %u%n", name, &k, &at) < 2)
        return;
    char *rest = m + at + (m[at] == ' ');
    if (!strcmp(name, "skipads")) {
        guard_skip_ads(k != 0);
        return;
    }
    if (!strcmp(name, "answer")) {
        int yes = 0;
        at = 0;
        sscanf(rest, "%d%n", &yes, &at);
        answer(k, yes, rest + at + (rest[at] == ' '));
        return;
    }
    if (!strcmp(name, "file")) {
        file_how(k, atoi(rest));
        return;
    }
    Tab *t = by_key(k);
    if (!strcmp(name, "new") || !strcmp(name, "private")) {
        if (!t && !leaving)
            open_tab(k, rest, *name == 'p');
        return;
    }
    if (!t)
        return;
    int n = sscanf(rest, "%d %d %d %d", &a, &b, &c, &d);
    cef_browser_t *w = t->browser;
    if (!strcmp(name, "key") || ((!strcmp(name, "touch") || !strcmp(name, "mouse")) && a == 2))
        copied_soon();
    if (!strcmp(name, "touch") && n == 4)
        touch(t, a, b, c, d);
    else if (!strcmp(name, "pick"))
        menu_picked(t, rest);
    else if (!strcmp(name, "paste")) {
        t->typed = 1;
        menu_paste(t, rest);
    }
    else if (!strcmp(name, "fill")) {
        t->typed = 1;
        login_fill(t, rest);
    }
    else if (!strcmp(name, "side") && n == 3)
        guard_side(t, a, b, c);
    else if (!strcmp(name, "look") && n == 3)
        guard_look(t, a, b, c);
    else if (!strcmp(name, "mouse") && n == 3)
        mouse(t, a, b, c);
    else if (!strcmp(name, "show") && n == 4)
        show(t, a, b, c, d);
    else if (!strcmp(name, "hide"))
        hide(t);
    else if (!strcmp(name, "go"))
        go(t, rest);
    else if (!strcmp(name, "back"))
        w->go_back(w);
    else if (!strcmp(name, "forward"))
        w->go_forward(w);
    else if (!strcmp(name, "reload"))
        w->reload(w);
    else if (!strcmp(name, "stop"))
        w->stop_load(w);
    else if (!strcmp(name, "close"))
        guard_close(t);
    else if (!strcmp(name, "pin"))
        t->pinned = a;
    else if (!strcmp(name, "unfull"))
        t->host->exit_fullscreen(t->host, 0); /* (0: the page is told even if its size stays.) */
    else if (!strcmp(name, "find") && n >= 2) {
        at = 0;
        sscanf(rest, "%d %d%n", &a, &b, &at);
        rest += at + (rest[at] == ' ');
        cef_string_t s = wide(rest);
        snprintf(t->words, sizeof t->words, "%s", rest);
        t->seek = t->words;
        /* (Its last argument is whether to go to a place, not only to count: for new words too.
           That they are new Chromium sees itself.) */
        t->host->find(t->host, &s, a ? b : 1, 0, 1);
        cef_string_clear(&s);
    } else if (!strcmp(name, "get")) {
        cef_string_t s = wide(rest);
        t->host->start_download(t->host, &s);
        cef_string_clear(&s);
    } else if (!strcmp(name, "unfind"))
        t->host->stop_finding(t->host, 1);
    else if (!strcmp(name, "read"))
        reader_ask(t, a);
    else if (!strcmp(name, "scroll"))
        t->scroll_to = a;
    else if (!strcmp(name, "focus"))
        t->host->set_focus(t->host, a);
    else if (!strcmp(name, "zoom") && a > 0)
        t->host->set_zoom_level(t->host, log(a / 100.0) / log(1.2));
    else if (!strcmp(name, "key") && n == 3)
        key(t, a, b, c);
    else if (!strcmp(name, "wheel") && n == 4) {
        cef_mouse_event_t e = { (int)(a / t->scale), (int)(b / t->scale), 0 };
        t->host->send_mouse_wheel_event(t->host, &e, -d * WHEEL_DELTA, c * WHEEL_DELTA);
    }
}

typedef struct Line {
    struct Line *next;
    char text[];
} Line;

static CRITICAL_SECTION lock;
static Line *first, **last = &first;
static int gone;

/* On Chromium's own thread: everything that has come. */
static void CEF_CALLBACK do_work(cef_task_t *s)
{
    (void)s;
    for (;;) {
        EnterCriticalSection(&lock);
        Line *l = first;
        if (l && !(first = l->next))
            last = &first;
        int end = !l && gone;
        LeaveCriticalSection(&lock);
        if (end && !leaving)
            leave();
        if (!l)
            return;
        obey(l->text);
        free(l);
    }
}

static DWORD WINAPI hear(void *arg)
{
    static char b[65537];
    (void)arg;
    for (;;) {
        UINT64 n = lz(WEB_NEXT, (UINT64)b, sizeof b - 1, 60000);
        int end = n == ~0ull;
        if (!n)
            continue;
        Line *l = end ? NULL : malloc(sizeof *l + n + 1);
        if (l) {
            memcpy(l->text, b, n);
            l->text[n] = 0;
            l->next = NULL;
            unsigned key;
            if (sscanf(l->text, "close %u", &key) == 1)
                hush(key);
        }
        EnterCriticalSection(&lock);
        int idle = !first;
        if (l) {
            *last = l;
            last = &l->next;
        }
        gone |= end;
        LeaveCriticalSection(&lock);
        if (idle || end)
            cef_post_task(TID_UI, &work);
        if (end)
            return 0;
    }
}

/* ---- Start ------------------------------------------------------------------------------------ */

#ifdef TRY
static void try_flags(cef_command_line_t *line, int first)
{
    char path[MAX_PATH + 16], b[256];
    GetModuleFileNameA(NULL, path, MAX_PATH);
    strcpy(strrchr(path, '\\') + 1, "flags.txt");
    FILE *f = fopen(path, "r");
    while (f && fgets(b, sizeof b, f)) {
        b[strcspn(b, "\r\n")] = 0;
        char *v = strchr(b, '=');
        if (v)
            *v++ = 0;
        if (!strncmp(b, "env:", 4)) {
            v[-1] = '=';
            _putenv(b + 4);
            continue;
        }
        if (!first)
            continue;
        cef_string_t n = wide(*b == '-' ? b + 1 : b), w = wide(v ? v : "");
        if (*b == '-')
            line->remove_switch(line, &n);
        else if (*b)
            line->append_switch_with_value(line, &n, &w);
        cef_string_clear(&n);
        cef_string_clear(&w);
    }
    if (f)
        fclose(f);
}
#endif

static void CEF_CALLBACK options(cef_app_t *s, const cef_string_t *process, cef_command_line_t *line)
{
    /* Without the graphics chip the processor draws. With it: Chromium's drawing process
     * uses OpenGL, which ANGLE turns into Vulkan, for vulkan-1.dll (apps/gpu3d). If that
     * doesn't start, or stops several times, Chromium goes on with the processor by itself.
     * (Videos are decoded by the processor either way.) */
    static const char *const without[] = { "disable-gpu", "disable-gpu-compositing" }, *const with[] = { "ignore-gpu-blocklist", "disable-accelerated-video-decode" };
    /* The rest keeps Chromium from starting services nobody here uses, and from calling home. */
    static const char *const on[] = { "disable-software-rasterizer", "disable-direct-composition", "process-per-site", "no-proxy-server", "disable-background-networking",
                                      "disable-component-update", "disable-domain-reliability", "disable-sync", "disable-breakpad", "disable-speech-api", "disable-audio-output", "enable-exclusive-audio", "no-pings", "no-first-run" };
    static const char *const value[][2] = { { "optimization-guide-performance-class", "2" }, { "touch-events", "enabled" }, { "audio-buffer-size", "1920" }, { "enable-features", "OverlayScrollbar" },
                                              /* (Google asked for the time, for its AI search, and connected to before any search.) */
                                              { "disable-features", "NetworkTimeServiceQuerying,PreconnectToSearch,AimEnabled,AimServerEligibilityEnabled,AimServerRequestOnStartupEnabled,AimServerRequestOnIdentityChangeEnabled,AimUrlNavigationFetchEnabled,ChromeWideEchoCancellation" } };
    (void)s;
    if (!process || !process->length) {
        int chip = lz(WEB_CHIP, 0, 0, 0) == 1;
        for (int i = 0; i < 2; i++) {
            cef_string_t n = wide((chip ? with : without)[i]);
            line->append_switch(line, &n);
            cef_string_clear(&n);
        }
        if (chip) {
            cef_string_t n = wide("use-angle"), v = wide("vulkan");
            line->append_switch_with_value(line, &n, &v);
            cef_string_clear(&n);
            cef_string_clear(&v);
        }
        for (size_t i = 0; i < sizeof on / sizeof *on; i++) {
            cef_string_t n = wide(on[i]);
            line->append_switch(line, &n);
            cef_string_clear(&n);
        }
        for (size_t i = 0; i < sizeof value / sizeof *value; i++) {
            cef_string_t n = wide(value[i][0]), v = wide(value[i][1]);
            line->append_switch_with_value(line, &n, &v);
            cef_string_clear(&n);
            cef_string_clear(&v);
        }
    }
#ifdef TRY
    /* A try-out build: more switches, one "name" or "name=value" a line, and "-name" for one
     * of the above to leave out, or "env:NAME=value", from flags.txt beside the program. */
    try_flags(line, !process || !process->length);
#endif
    DROP(line);
}

#define GIVE(type, name) static type *CEF_CALLBACK give_##name(cef_client_t *c) { (void)c; return &name; }
GIVE(cef_render_handler_t, render)
GIVE(cef_display_handler_t, display)
GIVE(cef_load_handler_t, load)
GIVE(cef_life_span_handler_t, life)
GIVE(cef_request_handler_t, request)
GIVE(cef_download_handler_t, download)
GIVE(cef_jsdialog_handler_t, dialog)
GIVE(cef_dialog_handler_t, files)
GIVE(cef_context_menu_handler_t, menu)
GIVE(cef_permission_handler_t, permission)
GIVE(cef_audio_handler_t, audio)
GIVE(cef_find_handler_t, find)

static cef_render_process_handler_t *CEF_CALLBACK give_renderer(cef_app_t *a) { (void)a; return &renderer; }
static cef_browser_process_handler_t *CEF_CALLBACK give_process(cef_app_t *a) { (void)a; return &process; }
static cef_request_context_handler_t *CEF_CALLBACK give_context(cef_browser_process_handler_t *p) { (void)p; return &guard_context; }

/* Chromium's own settings that differ from the start. */
static void settings(cef_request_context_t *c)
{
    static const struct { const char *name; int value; } set[] = {
        { "profile.cookie_controls_mode", 1 },     /* other sites' cookies inside a page: none, as in Brave */
        { "net.network_prediction_options", 2 },   /* no connections to places nobody has gone to yet */
    };
    cef_preference_manager_t *p = &c->base;
    for (size_t i = 0; i < sizeof set / sizeof *set; i++) {
        cef_value_t *v = cef_value_create();
        cef_string_t name = wide(set[i].name), why = { 0 };
        v->set_int(v, set[i].value);
        if (!p->set_preference(p, &name, v, &why))
            log_line("a setting wasn't taken: %s", set[i].name);
        cef_string_clear(&name);
        cef_string_clear(&why);
    }
}

/* The folder TEMP names, which Chromium wants there, without what the last run left. */
static void clean_temp(void)
{
    WIN32_FIND_DATAA f;
    char path[MAX_PATH + 16];
    CreateDirectoryA("C:\\TEMP", NULL);
    HANDLE h = FindFirstFileA("C:\\TEMP\\*.tmp", &f);
    if (h == INVALID_HANDLE_VALUE)
        return;
    do {
        snprintf(path, sizeof path, "C:\\TEMP\\%s", f.cFileName);
        DeleteFileA(path);
    } while (FindNextFileA(h, &f));
    FindClose(h);
}

int WINAPI WinMain(HINSTANCE self, HINSTANCE before, LPSTR line, int how)
{
    cef_main_args_t args = { self };
    char dir[MAX_PATH], path[MAX_PATH + 40];
    (void)before, (void)line, (void)how;
    cef_api_hash(CEF_API_VERSION, 0);
    OURS(app);
    OURS(renderer);
    renderer.on_focused_node_changed = focus_moved;
    renderer.on_process_message_received = reader_do;
    renderer.on_context_created = login_watch;
    renderer.on_browser_created = guard_tab_begins;
    renderer.on_browser_destroyed = guard_tab_ends;
    app.on_before_command_line_processing = options;
    app.get_render_process_handler = give_renderer;
    int code = cef_execute_process(&args, &app, NULL);
    if (code >= 0)
        return code; /* it was a helper */

    UINT64 screen = lz(SCREEN, 0, 0, 0);
    stride = (int)(UINT32)screen;
    lines = (int)(screen >> 32);
    for (int i = 0; i < PICTURES; i++)
        if (!(pictures[i] = (DWORD *)lz(WEB_PIXELS, i, 0, 0))) {
            log_line("this program is a part of the browser: open that");
            return 1;
        }

    clean_temp();
    offer_mover();
    GetModuleFileNameA(NULL, dir, sizeof dir);
    *strrchr(dir, '\\') = 0;
    guard_start();
    guard_lists(dir);
    OURS(process);
    process.get_default_request_context_handler = give_context;
    app.get_browser_process_handler = give_process;
    cef_settings_t s = { .size = sizeof s, .no_sandbox = 1, .windowless_rendering_enabled = 1, .log_severity = LOGSEVERITY_ERROR, .background_color = 0xFFFFFFFF, .disable_signal_handlers = 1 };
#ifdef TRY
    s.log_severity = LOGSEVERITY_INFO;
#endif
    s.root_cache_path = wide("C:\\Profile");
    s.cache_path = wide("C:\\Profile\\Default");
    s.log_file = wide("C:\\engine.log");
    /* Sites are told what this is: Chromium inside another program. As it is, the text says
     * plain Chrome, which it isn't, and YouTube's check of the browser finds that out: its
     * servers then stop sending the video after about a minute ("Something went wrong"). */
    snprintf(path, sizeof path, "CEF/%d.0 Chrome/%d.0.0.0", CEF_VERSION_MAJOR, CHROME_VERSION_MAJOR);
    s.user_agent_product = wide(path);
    s.resources_dir_path = wide(dir);
    snprintf(path, sizeof path, "%s\\locales", dir);
    s.locales_dir_path = wide(path);
    if (!cef_initialize(&args, &s, &app, NULL)) {
        code = cef_get_exit_code();
        log_line("Chromium didn't start: code %d", code);
        tell(NULL, "failed %d", code);
        return 3;
    }

    OURS(client);
    OURS(render);
    OURS(display);
    OURS(load);
    OURS(life);
    OURS(request);
    OURS(download);
    OURS(dialog);
    OURS(files);
    OURS(menu);
    OURS(permission);
    OURS(audio);
    OURS(work);
    OURS(find);
    find.on_find_result = found;
    client.get_find_handler = give_find;
    client.on_process_message_received = page_says;
    client.get_render_handler = give_render;
    client.get_display_handler = give_display;
    client.get_load_handler = give_load;
    client.get_life_span_handler = give_life;
    client.get_request_handler = give_request;
    client.get_download_handler = give_download;
    client.get_jsdialog_handler = give_dialog;
    client.get_dialog_handler = give_files;
    client.get_context_menu_handler = give_menu;
    client.get_permission_handler = give_permission;
    client.get_audio_handler = give_audio;
    render.get_view_rect = view_rect;
    render.get_screen_info = screen_info;
    render.on_paint = paint;
    render.on_popup_show = list_show;
    render.on_popup_size = list_size;
    render.on_virtual_keyboard_requested = keyboard;
    display.on_address_change = address;
    display.on_title_change = title;
    display.on_fullscreen_mode_change = full;
    display.on_console_message = console;
    load.on_loading_state_change = state;
    load.on_load_error = load_error;
    load.on_load_start = load_start;
    load.on_load_end = load_end;
    render.on_scroll_offset_changed = scrolled;
    audio.get_audio_parameters = plays;
    audio.on_audio_stream_packet = sound_comes;
    audio.on_audio_stream_stopped = sound_ends;
    audio.on_audio_stream_error = sound_fails;
    permission.on_request_media_access_permission = want_camera;
    permission.on_show_permission_prompt = want_more;
    life.on_before_popup = new_window;
    life.on_after_created = created;
    life.on_before_close = closed;
    request.on_before_browse = may_open;
    request.get_resource_request_handler = requests;
    request.on_render_process_terminated = process_gone;
    download.can_download = may_save;
    download.on_before_download = save_file;
    download.on_download_updated = save_state;
    dialog.on_jsdialog = page_dialog;
    dialog.on_before_unload_dialog = leave_dialog;
    files.on_file_dialog = choose_file;
    menu.on_before_context_menu = menu_wanted;
    menu.run_quick_menu = menu_quick;
    render.on_text_selection_changed = text_chosen;
    render.get_touch_handle_size = drop_size;
    render.on_touch_handle_state_changed = drop_moved;
    work.execute = do_work;
    InitializeCriticalSection(&lock);
    CloseHandle(CreateThread(NULL, 0, hear, NULL, 0, NULL));
    cef_request_context_t *all = cef_request_context_get_global_context();
    settings(all);
    all->base.base.release(&all->base.base);
    tell(NULL, "ready");
    cef_run_message_loop();
    if (secret)
        secret->base.base.release(&secret->base.base);
    cef_shutdown();
    return 0;
}
