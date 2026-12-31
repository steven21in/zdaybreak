/* The menu of a link, a picture, chosen text or a field: Chromium says what is under the
 * finger, the browser draws the menu and says what was picked. And the way out for what a
 * page copies: onto Zarus OS's own clipboard, which other programs paste from. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "engine.h"
#include "include/capi/cef_context_menu_handler_capi.h"
#include "include/capi/cef_task_capi.h"

/* Longer addresses (pictures written into the page itself) stay here: "+" is said for them. */
#define SAID 1500

/* What the last menu was about. */
static struct {
    int id;
    char *link, *picture;
} about;

static char *utf8_free(cef_string_userfree_t s)
{
    cef_string_utf8_t u = { 0 };
    if (s) {
        cef_string_to_utf8(s->str, s->length, &u);
        cef_string_userfree_free(s);
    }
    char *r = _strdup(u.str ? u.str : "");
    cef_string_utf8_clear(&u);
    return r;
}

static const char *said(const char *url)
{
    return !*url ? "-" : strlen(url) > SAID || strchr(url, ' ') ? "+" : url;
}

void CEF_CALLBACK menu_wanted(cef_context_menu_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_context_menu_params_t *p, cef_menu_model_t *m)
{
    Tab *t = of(b);
    (void)s;
    m->clear(m); /* (Chromium's own would want a window.) */
    if (t) {
        int can = p->get_edit_state_flags(p), kind = p->get_media_type(p);
        free(about.link);
        free(about.picture);
        about.id = t->id;
        about.link = utf8_free(p->get_unfiltered_link_url(p));
        about.picture = kind == CM_MEDIATYPE_IMAGE ? utf8_free(p->get_source_url(p)) : _strdup("");
        size_t room = 2 * SAID + 100;
        char *text = malloc(room);
        cef_string_userfree_t chosen = p->get_selection_text(p);
        char *words = utf8_free(chosen);
        /* (Its first words: enough to look for them, or to name them.) */
        size_t n = strlen(words);
        if (n > 400) {
            n = 400;
            while (n && (words[n] & 0xC0) == 0x80)
                n--;
            words[n] = 0;
        }
        text = realloc(text, room += n);
        if (text) {
            snprintf(text, room, "%s %s %s", said(about.link), said(about.picture), words);
            cef_string_t w = wide(text);
            tell(&w, "menu %u %d %d %d ", t->key, (int)(p->get_xcoord(p) * t->scale), (int)(p->get_ycoord(p) * t->scale),
                 (p->is_editable(p) ? 1 : 0) | !!(can & CM_EDITFLAG_CAN_CUT) << 1 | !!(can & CM_EDITFLAG_CAN_COPY) << 2 | !!(can & CM_EDITFLAG_CAN_SELECT_ALL) << 3);
            cef_string_clear(&w);
        }
        free(text);
        free(words);
    }
    DROP(f);
    DROP(p);
    DROP(m);
}

/* ---- Text chosen with a finger ------------------------------------------------------------- */

#define CHOSEN 200

void CEF_CALLBACK text_chosen(cef_render_handler_t *s, cef_browser_t *b, const cef_string_t *text, const cef_range_t *r)
{
    Tab *t = of(b);
    (void)s, (void)r;
    if (!t)
        return;
    t->chosen_size = text && text->str ? min(text->length, CHOSEN) : 0;
    if (!t->chosen && t->chosen_size)
        t->chosen = malloc(CHOSEN * sizeof *t->chosen);
    if (t->chosen && t->chosen_size)
        memcpy(t->chosen, text->str, t->chosen_size * sizeof *t->chosen);
}

/* Chromium asks for this one (no context menu) when a finger chose text or stays on a field. */
int CEF_CALLBACK menu_quick(cef_context_menu_handler_t *s, cef_browser_t *b, cef_frame_t *f, const cef_point_t *at, const cef_size_t *size, cef_quick_menu_edit_state_flags_t can, cef_run_quick_menu_callback_t *cb)
{
    Tab *t = of(b);
    (void)s;
    if (t) {
        int field = !!(can & (QM_EDITFLAG_CAN_PASTE | QM_EDITFLAG_CAN_CUT));
        char16_t line[CHOSEN + 4] = { '-', ' ', '-', ' ' };
        size_t n = t->chosen ? t->chosen_size : 0;
        if (n)
            memcpy(line + 4, t->chosen, n * sizeof *line);
        cef_string_t w = { line, n + 4, NULL };
        free(about.link);
        free(about.picture);
        about.link = about.picture = NULL;
        /* (Under the text and its drops.) */
        tell(&w, "menu %u %d %d %d ", t->key, (int)(at->x * t->scale), (int)((at->y + size->height + 26) * t->scale),
             field | !!(can & QM_EDITFLAG_CAN_CUT) << 1 | !!(can & QM_EDITFLAG_CAN_COPY) << 2 | field << 3);
    }
    cb->cancel(cb); /* (What was picked comes as a message.) */
    DROP(cb);
    DROP(f);
    return 1;
}

enum { DROP_DIP = 24 };

int drop_side(const Tab *t) { return (int)(DROP_DIP * t->scale); }

void CEF_CALLBACK drop_size(cef_render_handler_t *s, cef_browser_t *b, cef_horizontal_alignment_t side, cef_size_t *size)
{
    (void)s, (void)side;
    DROP(b);
    size->width = size->height = DROP_DIP;
}

void CEF_CALLBACK drop_moved(cef_render_handler_t *s, cef_browser_t *b, const cef_touch_handle_state_t *n)
{
    Tab *t = of(b);
    struct Drop *d = NULL;
    (void)s;
    if (!t)
        return;
    for (int i = 0; i < 3 && !d; i++)
        if (t->drops[i].id == n->touch_handle_id && t->drops[i].known)
            d = &t->drops[i]; /* (Also one that is off: only what changed is said.) */
    for (int i = 0; i < 6 && !d; i++)
        if (i < 3 ? !t->drops[i].known : !t->drops[i - 3].on) {
            d = &t->drops[i % 3];
            *d = (struct Drop){ .id = n->touch_handle_id, .known = 1 };
        }
    if (!d)
        return;
    if (n->flags & CEF_THS_FLAG_ENABLED)
        d->on = n->enabled;
    if (n->flags & CEF_THS_FLAG_ORIENTATION)
        d->side = n->orientation;
    if (n->flags & CEF_THS_FLAG_ORIGIN) {
        d->x = n->origin.x;
        d->y = n->origin.y;
    }
    if (n->flags & CEF_THS_FLAG_ALPHA)
        d->alpha = n->alpha;
    t->host->invalidate(t->host, PET_VIEW);
}

/* A round drop; the corner towards the text is square. In 4 x 4 points each. */
DWORD drop_over(const Tab *t, const struct Drop *d, int x, int y, DWORD under)
{
    int r = drop_side(t) * 2, in = 0;
    for (int i = 0; i < 16; i++) {
        int px = x * 4 + i % 4 - r, py = y * 4 + i / 4 - r;
        int corner = py < 0 && (d->side == CEF_HORIZONTAL_ALIGNMENT_LEFT ? px >= 0 : d->side == CEF_HORIZONTAL_ALIGNMENT_RIGHT && px < 0);
        in += corner || px * px + py * py <= r * r;
    }
    DWORD out = 0xFF000000;
    for (int s = 0; s < 24; s += 8)
        out |= (((under >> s & 255) * (16 - in) + (0x1A73E8 >> s & 255) * in) / 16) << s;
    return out;
}

void menu_picked(Tab *t, const char *what)
{
    const char *url = !strcmp(what, "savelink") || !strcmp(what, "copylink") ? about.link : about.picture;
    cef_frame_t *f = t->browser->get_focused_frame(t->browser);
    if (!f) /* (The page hasn't had the keys yet.) */
        f = t->browser->get_main_frame(t->browser);
    if (f && !strcmp(what, "copy"))
        f->copy(f);
    else if (f && !strcmp(what, "cut"))
        f->cut(f);
    else if (f && !strcmp(what, "all"))
        f->select_all(f);
    else if (about.id == t->id && url && *url) {
        cef_string_t u = wide(url);
        if (!strncmp(what, "save", 4))
            t->host->start_download(t->host, &u);
        else if (!strncmp(what, "copy", 4))
            tell(&u, "copied %u ", t->key);
        cef_string_clear(&u);
    }
    if (f)
        DROP(f);
    copied_soon();
}

/* ---- What was copied ----------------------------------------------------------------------- */

static cef_task_t look;
static DWORD last;
static int coming;

static void CEF_CALLBACK look_now(cef_task_t *s)
{
    (void)s;
    coming = 0;
    DWORD n = GetClipboardSequenceNumber();
    if (n == last)
        return;
    if (!OpenClipboard(NULL)) {
        copied_soon();
        return;
    }
    last = n;
    HANDLE h = GetClipboardData(CF_UNICODETEXT);
    const WCHAR *w = h ? GlobalLock(h) : NULL;
    if (w) {
        /* (A message is one line: its ends travel as U+2028. The browser takes 64 KB.) */
        size_t size = min(GlobalSize(h) / sizeof *w, 20000), k = 0;
        char16_t *to = malloc((size + 1) * sizeof *to);
        for (size_t i = 0; to && i < size && w[i]; i++)
            if (w[i] != '\r')
                to[k++] = w[i] == '\n' ? 0x2028 : w[i];
        if (k) {
            cef_string_t text = { to, k, NULL };
            tell(&text, "copied 0 ");
        }
        free(to);
        GlobalUnlock(h);
    }
    CloseClipboard();
}

/* What the person pastes (Zarus OS's clipboard is lent for that only): by way of
 * Windows' own, so that the page sees a real paste. */
void menu_paste(Tab *t, const char *text)
{
    cef_string_t w = wide(text);
    HGLOBAL h = GlobalAlloc(GMEM_MOVEABLE, (2 * w.length + 1) * sizeof(WCHAR));
    WCHAR *to = h ? GlobalLock(h) : NULL;
    if (to) {
        for (size_t i = 0; i < w.length; i++) {
            if (w.str[i] == 0x2028)
                *to++ = '\r';
            *to++ = w.str[i] == 0x2028 ? '\n' : w.str[i];
        }
        *to = 0;
        GlobalUnlock(h);
        if (OpenClipboard(NULL)) {
            EmptyClipboard();
            if (!SetClipboardData(CF_UNICODETEXT, h))
                GlobalFree(h);
            CloseClipboard();
            copied_soon();
            last = GetClipboardSequenceNumber(); /* (This one came from there.) */
            cef_frame_t *f = t->browser->get_focused_frame(t->browser);
            if (f) {
                f->paste(f);
                DROP(f);
            }
        } else
            GlobalFree(h);
    }
    cef_string_clear(&w);
}

/* A key, a click or a finger may have copied something: look in a moment. */
void copied_soon(void)
{
    if (!look.execute) {
        OURS(look);
        look.execute = look_now;
        last = GetClipboardSequenceNumber();
    }
    if (!coming)
        coming = cef_post_delayed_task(TID_UI, &look, 250);
}
