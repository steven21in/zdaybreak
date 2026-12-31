/* What engine.c and guard.c share. */
#include <windows.h>
#include "include/capi/cef_app_capi.h"
#include "include/capi/cef_browser_capi.h"
#include "include/capi/cef_client_capi.h"
#include "include/capi/cef_task_capi.h"
#include "include/capi/cef_request_context_capi.h"

/* ---- Objects of ours that Chromium keeps: all live as long as the program ----------- */

void CEF_CALLBACK keep(cef_base_ref_counted_t *s);
int CEF_CALLBACK never(cef_base_ref_counted_t *s);
int CEF_CALLBACK always(cef_base_ref_counted_t *s);
#define OURS(x) ((x).base = (cef_base_ref_counted_t){ sizeof(x), keep, never, always, always })
/* What Chromium hands us is ours to give back. */
#define DROP(x) ((x) ? (x)->base.release(&(x)->base) : 0)

/* ---- Tabs ------------------------------------------------------------------------------ */

typedef struct Tab {
    struct Tab *next;
    unsigned key;
    int id;
    cef_browser_t *browser;
    cef_browser_host_t *host;
    int slot; /* -1: not on screen */
    int w, h; /* in pixels of the screen */
    double scale;
    /* An open list (a page's select): its place and picture, over the page's. */
    cef_rect_t list;
    int list_shown, list_w, list_h;
    DWORD *list_px;
    /* Sleep (guard.c). */
    int pinned, loading, sound, typed, dark, frozen, closing;
    int last_message;       /* closes when Chromium has answered this */
    ULONGLONG hidden;       /* since when (ms) */
    int scroll, scroll_to;  /* how far the page is scrolled, and is to be once it's there */
    int side_asked; /* the message that asks if a page has a use for a sideways finger */
    /* The mouse: its button is held, and the last press (a second one soon after, near it, is
     * a double click). */
    int held, clicks, click_x, click_y;
    /* The drops at the ends of chosen text, for fingers to move (menu.c). */
    struct Drop {
        int id, known, on, side, x, y;
        float alpha;
    } drops[3];
    char16_t *chosen; /* the chosen text's start */
    size_t chosen_size;
    int secret; /* a private tab */
    int reading; /* its article shows alone (reader.c) */
    /* The script that skips YouTube's ads is in, its number at Chromium, and the message whose
     * answer brings that. */
    int adless, adless_asked;
    char adless_id[40];
    char words[200], *seek; /* looked for: the page is to be scrolled there */
    /* Someone signs in (login.c): with what, where and when; or only their name so far. */
    char *login_name, *login_secret, login_site[300], login_named[300];
    ULONGLONG login_when;
    ULONGLONG clicked;
    cef_registration_t *hears;
} Tab;

extern Tab *tabs;

void log_line(const char *f, ...);
void tell(const cef_string_t *text, const char *f, ...);
cef_string_t wide(const char *s);
/* The tab of `b`, which is given back. */
Tab *of(cef_browser_t *b);

/* ---- menu.c ------------------------------------------------------------------------------ */

void CEF_CALLBACK menu_wanted(cef_context_menu_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_context_menu_params_t *p, cef_menu_model_t *m);
/* WHAT was picked: copy, cut, all, copylink, copypicture, savelink, savepicture. */
void menu_picked(Tab *t, const char *what);
int CEF_CALLBACK menu_quick(cef_context_menu_handler_t *s, cef_browser_t *b, cef_frame_t *f, const cef_point_t *at, const cef_size_t *size, cef_quick_menu_edit_state_flags_t can, cef_run_quick_menu_callback_t *cb);
void CEF_CALLBACK text_chosen(cef_render_handler_t *s, cef_browser_t *b, const cef_string_t *text, const cef_range_t *r);
void CEF_CALLBACK drop_size(cef_render_handler_t *s, cef_browser_t *b, cef_horizontal_alignment_t side, cef_size_t *size);
void CEF_CALLBACK drop_moved(cef_render_handler_t *s, cef_browser_t *b, const cef_touch_handle_state_t *n);
/* The colour of `t`'s drops at (x, y) over `under`, both in the screen's pixels. */
DWORD drop_over(const Tab *t, const struct Drop *d, int x, int y, DWORD under);
/* How wide and high a drop is, in the screen's pixels. */
int drop_side(const Tab *t);
void menu_paste(Tab *t, const char *text);
void copied_soon(void);

/* ---- reader.c ---------------------------------------------------------------------------- */

/* Show the page's article alone (1 light, 2 dark), or the page again (0). */
void reader_ask(Tab *t, int way);
/* Its process says what shows now: 0 the page, 1 the article, -1 none was found. */
void reader_says(Tab *t, int now);
/* Another page came. */
void reader_gone(Tab *t);
int CEF_CALLBACK reader_do(cef_render_process_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_process_id_t from, cef_process_message_t *m);

/* ---- login.c ----------------------------------------------------------------------------- */

/* In a page's process. */
void CEF_CALLBACK login_watch(cef_render_process_handler_t *s, cef_browser_t *b, cef_frame_t *f, struct _cef_v8_context_t *c);
void login_put(cef_frame_t *f, struct _cef_list_value_t *l);
/* In the browser's: what a page said (0: not about this), a name and password for it, and
 * nothing of them is kept any more. */
int login_heard(Tab *t, cef_frame_t *f, const char *what, struct _cef_list_value_t *l);
void login_fill(Tab *t, char *rest);
void login_drop(Tab *t);

/* ---- guard.c ----------------------------------------------------------------------------- */

/* Before Chromium starts: read the ad lists beside the program. */
void guard_lists(const char *dir);
/* Once it has started. */
void guard_start(void);
/* The person's rules for a site: "HOST LEVEL SCRIPTS SECURE DARK CAMERA FORGET". */
void guard_rules(const char *text);
/* Skip YouTube's video ads in pages that open from now on (the person's choice: not at first). */
void guard_skip_ads(int on);
/* What the process of a new tab that opens `url` is told. */
struct _cef_dictionary_value_t *guard_extra(const char *url);
void CEF_CALLBACK guard_tab_begins(cef_render_process_handler_t *s, cef_browser_t *b, struct _cef_dictionary_value_t *extra);
void CEF_CALLBACK guard_tab_ends(cef_render_process_handler_t *s, cef_browser_t *b);
/* In a page's process, before any script of the page: put ours in, if it is YouTube's. */
void guard_page_begins(cef_browser_t *b, cef_frame_t *f, struct _cef_v8_context_t *c);
/* Scroll the page to the place found, (x, y) in it and h high. */
void guard_seek(Tab *t, int x, int y, int h);
/* The same rules, and the settings all pages have, for the private tabs' store. */
void guard_rules_for(cef_request_context_t *c);
/* The private tabs' store, while there are any (NULL: none). */
extern cef_request_context_t *secret;
/* A finger on the page moves sideways, from X, Y: the browser is told if the page has no use
 * for that (it doesn't scroll there, and no script of its own answers it). */
void guard_side(Tab *t, int right, int x, int y);
/* The video in full screen: how big (of 1000), and how far off the middle (of 10,000 for the
 * screen's width and height). */
void guard_look(Tab *t, int size, int x, int y);
/* 1: the page may not be opened, because it isn't encrypted (the browser was told). */
int guard_page(Tab *t, const cef_string_t *url);
void guard_loading(Tab *t, cef_frame_t *f);
void guard_loaded(Tab *t);
void guard_opened(Tab *t);
void guard_closed(Tab *t);
void guard_shown(Tab *t);
void guard_hidden(Tab *t);
/* Close a tab (all of them), after clearing what the person's rules say. */
void guard_close(Tab *t);
void guard_close_all(void);
/* May the page of `b` (given back) use the camera or microphone? 0 ask, 1 yes, 2 no. */
int guard_camera(Tab *t);
extern cef_resource_request_handler_t guard_requests;
extern cef_request_context_handler_t guard_context;
