/* What a page may do, for the browser's engine: ads and trackers, the person's rules for
 * each site, and tabs that sleep.
 *
 * - Every request of every page is compared with the ad lists (adblock/, Brave's library)
 *   before Chromium sends it. ADBLOCK.TXT beside the program holds the lists.
 * - YouTube's own video ads can't be told by their address: youtube.h takes them out in the page,
 *   if the person has turned that on.
 * - A site's rules: blocking off, on or strict (strict also turns JavaScript's optimising
 *   compilers off there, a common way in for attacks), scripts, encrypted pages only, dark
 *   pages, camera and microphone, and whether to forget the site when its last tab closes.
 * - A tab out of sight for SLEEP_AFTER stops running. When the computer runs low on memory
 *   (low_memory), such tabs are closed here and the browser opens them again when they are
 *   looked at. Pinned tabs, tabs with sound and tabs somebody has typed in are left alone.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "engine.h"
#include "youtube.h"
#include "include/capi/cef_cookie_capi.h"
#include "include/capi/cef_v8_capi.h"
#include "include/capi/cef_devtools_message_observer_capi.h"
#include "include/capi/cef_values_capi.h"

#ifndef SLEEP_AFTER
#define SLEEP_AFTER 300000ull /* ms */
#endif
#ifndef CLOSE_AFTER
#define CLOSE_AFTER 30000ull /* ms, when memory is low */
#endif
#ifndef LOOK_EVERY
#define LOOK_EVERY 15000 /* ms, while tabs are out of sight */
#define LOOK_LOW 2000 /* the same while memory is low: the kernel closes the whole browser 20 s later */
#endif

/* ADBLOCK.DLL (adblock/src/lib.rs). NULL while the lists aren't there: nothing is blocked. */
static int (*blocks)(const char *url, const char *page, const char *kind, const char *method);
static char *(*hides)(const char *url, size_t *len);
static void (*give_back)(char *p, size_t len);

cef_resource_request_handler_t guard_requests;
cef_request_context_handler_t guard_context;
static cef_task_t look, report, late;
static cef_cookie_visitor_t cookies;
static cef_dev_tools_message_observer_t answers;

/* ---- Text --------------------------------------------------------------------------------- */

/* (To be freed.) */
static char *utf8(const cef_string_t *s)
{
    cef_string_utf8_t u = { 0 };
    char *r = NULL;
    if (s && s->str && cef_string_utf16_to_utf8(s->str, s->length, &u) && (r = malloc(u.length + 1))) {
        memcpy(r, u.str, u.length);
        r[u.length] = 0;
    }
    cef_string_utf8_clear(&u);
    return r ? r : calloc(1, 1);
}

static char *utf8_of(cef_string_userfree_t s)
{
    char *r = utf8(s);
    if (s)
        cef_string_userfree_free(s);
    return r;
}

#define HOST 256

/* "https://www.site.org/a" -> "site.org" (as host() in apps/browser/src/model.rs). */
static void host_of(const char *url, char *host)
{
    const char *p = strstr(url, "://");
    p = p ? p + 3 : url;
    size_t n = strcspn(p, "/?#");
    const char *at = memchr(p, '@', n);
    if (at) {
        n -= at + 1 - p;
        p = at + 1;
    }
    if (n > 4 && !strncmp(p, "www.", 4)) {
        p += 4;
        n -= 4;
    }
    n = min(n, HOST - 1);
    memcpy(host, p, n);
    host[n] = 0;
}

/* ---- Rules ---------------------------------------------------------------------------------- */

typedef struct Rule {
    struct Rule *next;
    char host[HOST];
    int level, scripts, secure, dark, camera, forget;
    int hidden; /* made in a private tab: nothing of it may be kept */
} Rule;

/* Requests are looked at on another thread of Chromium's than everything else here. */
static CRITICAL_SECTION lock;
static Rule *rules;

static Rule rule_for(const char *url)
{
    Rule r = { .level = 1, .scripts = 1, .secure = 1 };
    host_of(url, r.host);
    EnterCriticalSection(&lock);
    for (Rule *o = rules; o; o = o->next)
        if (!strcmp(o->host, r.host)) {
            r = *o;
            break;
        }
    LeaveCriticalSection(&lock);
    return r;
}

static char *page_url(Tab *t)
{
    cef_frame_t *f = t->browser ? t->browser->get_main_frame(t->browser) : NULL;
    char *u = f ? utf8_of(f->get_url(f)) : utf8(NULL);
    DROP(f);
    return u;
}

static int open_on(const char *host)
{
    for (Tab *t = tabs; t; t = t->next) {
        if (t->closing || t->secret) /* (Private tabs have a store of their own.) */
            continue;
        char *u = page_url(t), h[HOST];
        host_of(u, h);
        free(u);
        if (!strcmp(h, host))
            return 1;
    }
    return 0;
}

/* A cookie of `domain` (".www.site.org") belongs to a site that is to be forgotten? */
static int gone(const char *domain)
{
    int r = 0;
    domain += *domain == '.';
    EnterCriticalSection(&lock);
    for (Rule *o = rules; o && !r; o = o->next) {
        size_t d = strlen(domain), h = strcspn(o->host, ":");
        r = o->forget && !o->hidden && d >= h && !strncmp(domain + d - h, o->host, h) && (d == h || domain[d - h - 1] == '.') && !open_on(o->host);
    }
    LeaveCriticalSection(&lock);
    return r;
}

static int CEF_CALLBACK cookie(cef_cookie_visitor_t *s, const cef_cookie_t *c, int n, int all, int *del)
{
    char *d = utf8(&c->domain);
    (void)s, (void)n, (void)all;
    *del = gone(d);
    free(d);
    return 1;
}

static void sweep_cookies(void)
{
    cef_cookie_manager_t *c = cef_cookie_manager_get_global_manager(NULL);
    if (c) {
        c->visit_all_cookies(c, &cookies);
        c->flush_store(c, NULL);
    }
    DROP(c);
}

/* DevTools' `method` with one text (or none). Returns the message's number. */
static int devtools(Tab *t, const char *method, const char *key, const char *text)
{
    cef_dictionary_value_t *d = cef_dictionary_value_create();
    cef_string_t m = wide(method);
    if (key) {
        cef_string_t k = wide(key), v = wide(text);
        d->set_string(d, &k, &v);
        cef_string_clear(&k);
        cef_string_clear(&v);
    }
    int r = t->host->execute_dev_tools_method(t->host, 0, &m, d);
    cef_string_clear(&m);
    return r;
}

static int skip_ads;

/* Have the script that skips YouTube's ads run in the tab's pages from the next one on, or not
 * any more. */
static void adless(Tab *t, int on)
{
    if (t->adless == on)
        return;
    t->adless = on;
    if (on && !t->adless_asked)
        t->adless_asked = devtools(t, "Page.addScriptToEvaluateOnNewDocument", "source", youtube_ads);
    if (!on && *t->adless_id) { /* (Without its number yet: once that comes, in `answered`.) */
        devtools(t, "Page.removeScriptToEvaluateOnNewDocument", "identifier", t->adless_id);
        *t->adless_id = 0;
        t->adless_asked = 0;
    }
}

void guard_skip_ads(int on)
{
    /* (Once a tab goes to YouTube, the rule for that site counts too: guard_page.) */
    skip_ads = on;
    for (Tab *t = tabs; t; t = t->next)
        if (t->host)
            adless(t, on);
}

/* What is put in while a tab opens its first page comes too late for that page: its process
 * is told as it is made. */
cef_dictionary_value_t *guard_extra(const char *url)
{
    char h[HOST];
    host_of(url, h);
    if (!skip_ads || !strstr(h, "youtube") || rule_for(url).level < 1)
        return NULL;
    cef_dictionary_value_t *d = cef_dictionary_value_create();
    cef_string_t k = wide("skipads");
    d->set_bool(d, &k, 1);
    cef_string_clear(&k);
    return d;
}

/* In a page's process: the tabs whose first page is to skip ads. */
static int firsts[64];

void CEF_CALLBACK guard_tab_begins(cef_render_process_handler_t *s, cef_browser_t *b, cef_dictionary_value_t *extra)
{
    cef_string_t k = wide("skipads");
    (void)s;
    if (extra && extra->get_bool(extra, &k))
        for (size_t i = 0; i < sizeof firsts / sizeof *firsts; i++)
            if (!firsts[i]) {
                firsts[i] = b->get_identifier(b);
                break;
            }
    cef_string_clear(&k);
    DROP(extra);
    DROP(b);
}

void CEF_CALLBACK guard_tab_ends(cef_render_process_handler_t *s, cef_browser_t *b)
{
    (void)s;
    for (size_t i = 0; i < sizeof firsts / sizeof *firsts; i++)
        if (firsts[i] == b->get_identifier(b))
            firsts[i] = 0;
    DROP(b);
}

/* Run a script in the page. */
static int put(cef_v8_context_t *c, const char *js)
{
    int yes = 0;
    cef_string_t none = { 0 }, code = wide(js);
    cef_v8_value_t *r = NULL;
    cef_v8_exception_t *e = NULL;
    if (c->eval(c, &code, &none, 0, &r, &e) && r && r->is_bool(r))
        yes = r->get_bool_value(r);
    cef_string_clear(&code);
    DROP(r);
    DROP(e);
    return yes;
}

void guard_page_begins(cef_browser_t *b, cef_frame_t *f, cef_v8_context_t *c)
{
    char h[HOST], *u = utf8_of(f->get_url(f));
    host_of(u, h);
    free(u);
    if (!strstr(h, "youtube"))
        return;
    put(c, youtube);
    for (size_t i = 0; f->is_main(f) && i < sizeof firsts / sizeof *firsts; i++)
        if (firsts[i] && firsts[i] == b->get_identifier(b) && put(c, "history.length < 2"))
            put(c, youtube_ads);
}

/* Run a script in the page. Returns the message whose answer brings what it returned. */
static int evaluate(Tab *t, const char *js)
{
    cef_dictionary_value_t *d = cef_dictionary_value_create();
    cef_string_t m = wide("Runtime.evaluate"), k = wide("expression"), v = wide(js), wait = wide("awaitPromise"), plain = wide("returnByValue");
    d->set_string(d, &k, &v);
    d->set_bool(d, &wait, 1);
    d->set_bool(d, &plain, 1);
    int r = t->host->execute_dev_tools_method(t->host, 0, &m, d);
    cef_string_clear(&m);
    cef_string_clear(&k);
    cef_string_clear(&v);
    cef_string_clear(&wait);
    cef_string_clear(&plain);
    return r;
}

/* Is a finger moving sideways from there of no use to the page? (Nothing under it scrolls that
 * way, is drawn or slid by hand, or takes the movement for itself, and the page isn't zoomed.) */
static const char side[] =
    "(async (x, y, right) => {"
    "  if (window.visualViewport && visualViewport.scale > 1.01) return false;"
    "  const room = e => right ? e.scrollLeft > 0 : e.scrollLeft + e.clientWidth < e.scrollWidth - 1;"
    "  let e = document.elementFromPoint(x * innerWidth, y * innerHeight);"
    "  for (let i; e && e.shadowRoot && (i = e.shadowRoot.elementFromPoint(x * innerWidth, y * innerHeight)) && i !== e;) e = i;"
    "  for (; e; e = e.parentElement || (e.getRootNode().host || null)) {"
    "    if (e.matches('iframe, embed, object, input[type=range], [role=slider], [draggable=true]')) return false;"
    "    const s = getComputedStyle(e);"
    "    if (!/auto|manipulation|pan-x/.test(s.touchAction)) return false;"
    "    if (/auto|scroll/.test(s.overflowX) && room(e)) return false;"
    "  }"
    "  const all = document.scrollingElement;"
    "  if (all && room(all) && getComputedStyle(all).overflowX !== 'hidden') return false;"
    "  return await new Promise(done => {"
    "    const look = e => { removeEventListener('touchmove', look); done(!(e && e.defaultPrevented)); };"
    "    addEventListener('touchmove', look, { passive: true });"
    "    setTimeout(look, 250);"
    "  });"
    "})(%.4f, %.4f, %s)";

void guard_side(Tab *t, int right, int x, int y)
{
    char js[sizeof side + 40];
    if (t->w < 1 || t->h < 1)
        return;
    snprintf(js, sizeof js, side, (double)x / t->w, (double)y / t->h, right ? "true" : "false");
    t->side_asked = evaluate(t, js);
}

/* (A video that is the full screen itself can't be made bigger, but can show a part.) */
static const char closer[] =
    "((size, x, y) => {"
    "  const names = ['scale', 'translate', 'object-view-box'], f = document.fullscreenElement;"
    "  const all = [...document.querySelectorAll('video')];"
    "  if (size === 1 || !f) {"
    "    for (const v of all) for (const n of names) if (v.style.getPropertyPriority(n)) v.style.removeProperty(n);"
    "    return;"
    "  }"
    "  const set = (v, n, to) => v.style.setProperty(n, to, 'important');"
    "  if (f.matches('video')) {"
    "    const room = (1 - 1 / size) * 50, part = (d, sign) => Math.max(0, room + sign * d * 100 / size) + '%%';"
    "    return set(f, 'object-view-box', `inset(${part(y, -1)} ${part(x, 1)} ${part(y, 1)} ${part(x, -1)})`);"
    "  }"
    "  const area = v => v.clientWidth * v.clientHeight;"
    "  const v = all.filter(v => f.contains(v)).sort((a, b) => area(b) - area(a))[0];"
    "  if (v) { set(v, 'scale', size); set(v, 'translate', `${x * innerWidth}px ${y * innerHeight}px`); }"
    "})(%.3f, %.4f, %.4f)";

void guard_look(Tab *t, int size, int x, int y)
{
    char js[sizeof closer + 40];
    snprintf(js, sizeof js, closer, size / 1000.0, x / 10000.0, y / 10000.0);
    evaluate(t, js);
}

/* Chromium marks the place it found, but CEF 158 has it stay where it is. First what scrolls
 * inside the page and has the words, then the page. */
static const char seeker[] =
    "((x, y, h, w) => {"
    "  for (const e of document.body.querySelectorAll('*')) {"
    "    if (e.scrollHeight < e.clientHeight + 4 || !/auto|scroll/.test(getComputedStyle(e).overflowY)) continue;"
    "    const r = e.getBoundingClientRect(), top = r.top - e.scrollTop, was = e.scrollTop;"
    "    if (x < r.left || x > r.right || y < top || y > top + e.scrollHeight || y >= r.top && y + h <= r.bottom) continue;"
    "    if (!e.textContent.toLowerCase().includes(w.toLowerCase())) continue;"
    "    e.scrollTo({ top: y - top - e.clientHeight / 3, behavior: 'instant' });"
    "    y -= e.scrollTop - was;"
    "  }"
    "  if (y < 0 || y + h > innerHeight) scrollBy({ top: y - innerHeight / 3, behavior: 'instant' });"
    "})(%d, %d, %d, decodeURIComponent('%s'))";

void guard_seek(Tab *t, int x, int y, int h)
{
    char js[sizeof seeker + 60 + 3 * sizeof t->words], w[3 * sizeof t->words + 1] = "";
    size_t n = strlen(t->words);
    /* (Cut, the last letter may be half a one.) */
    while (n == sizeof t->words - 1 && n && (t->words[n - 1] & 0x80))
        t->words[--n] = 0;
    for (size_t i = 0; i < n; i++)
        sprintf(w + 3 * i, "%%%02X", (unsigned char)t->words[i]);
    snprintf(js, sizeof js, seeker, x, y, h, w);
    evaluate(t, js);
}

static void darken(Tab *t, int on)
{
    if (t->dark == on)
        return;
    t->dark = on;
    cef_dictionary_value_t *d = cef_dictionary_value_create();
    cef_string_t m = wide("Emulation.setAutoDarkModeOverride"), k = wide("enabled");
    if (on) /* (Without it: as usual again.) */
        d->set_bool(d, &k, 1);
    t->host->execute_dev_tools_method(t->host, 0, &m, d);
    cef_string_clear(&m);
    cef_string_clear(&k);
}

static void tell_chromium(const Rule *n, cef_request_context_t *c)
{
    /* What Chromium itself keeps for each site. */
    const struct { cef_content_setting_types_t type; cef_content_setting_values_t value; } set[] = {
        { CEF_CONTENT_SETTING_TYPE_JAVASCRIPT, n->scripts ? CEF_CONTENT_SETTING_VALUE_DEFAULT : CEF_CONTENT_SETTING_VALUE_BLOCK },
        { CEF_CONTENT_SETTING_TYPE_JAVASCRIPT_OPTIMIZER, n->level < 2 ? CEF_CONTENT_SETTING_VALUE_DEFAULT : CEF_CONTENT_SETTING_VALUE_BLOCK },
    };
    for (int way = 0; c && way < 4; way++) {
        char u[HOST + 16];
        snprintf(u, sizeof u, "%s://%s%s/", way & 1 ? "http" : "https", way & 2 ? "www." : "", n->host);
        for (size_t i = 0; i < sizeof set / sizeof *set; i++) {
            /* (Processes are for a site whatever the port: so is what they are started with.) */
            char *port = strchr(u + 8, ':');
            if (port && set[i].type == CEF_CONTENT_SETTING_TYPE_JAVASCRIPT_OPTIMIZER)
                strcpy(port, "/");
            cef_string_t s = wide(u);
            c->set_content_setting(c, &s, &s, set[i].type, set[i].value);
            cef_string_clear(&s);
        }
    }
}

void guard_rules_for(cef_request_context_t *c)
{
    EnterCriticalSection(&lock);
    for (Rule *r = rules; r; r = r->next)
        tell_chromium(r, c);
    LeaveCriticalSection(&lock);
}

void guard_rules(const char *text)
{
    Rule n = { 0 }, *r;
    if (sscanf(text, "%255s %d %d %d %d %d %d %d", n.host, &n.level, &n.scripts, &n.secure, &n.dark, &n.camera, &n.forget, &n.hidden) != 8)
        return;
    EnterCriticalSection(&lock);
    for (r = rules; r && strcmp(r->host, n.host); r = r->next)
        ;
    if (!r && (r = calloc(1, sizeof *r))) {
        r->next = rules;
        rules = r;
    }
    if (r) {
        n.next = r->next;
        *r = n;
    }
    LeaveCriticalSection(&lock);

    cef_request_context_t *c = cef_request_context_get_global_context();
    if (!n.hidden)
        tell_chromium(&n, c);
    if (c)
        c->base.base.release(&c->base.base);
    if (secret)
        tell_chromium(&n, secret);
    for (Tab *t = tabs; t; t = t->next) {
        char *u = page_url(t), h[HOST];
        host_of(u, h);
        if (!strcmp(h, n.host))
            darken(t, n.dark);
        free(u);
    }
    if (n.forget && !n.hidden && !open_on(n.host))
        sweep_cookies(); /* What the last run had no time for. */
}

int guard_page(Tab *t, const cef_string_t *url)
{
    char *u = utf8(url);
    Rule r = rule_for(u);
    int no = !strncmp(u, "http://", 7) && r.secure;
    if (strstr(r.host, "youtube"))
        adless(t, skip_ads && r.level > 0);
    if (no)
        tell(url, "insecure %u ", t->key);
    free(u);
    return no;
}

int guard_camera(Tab *t)
{
    char *u = page_url(t);
    int r = rule_for(u).camera;
    free(u);
    return r;
}

/* ---- Ads and trackers ------------------------------------------------------------------------ */

/* What was blocked for a page: one for each server and kind of request. */
typedef struct What {
    struct What *next;
    const char *kind; /* (one of kind_of's) */
    unsigned n, told;
    char host[HOST];
} What;

/* The most of them for a page; what comes after is only counted. */
#define WHATS 200
/* The most addresses to know again. */
#define SEEN 4096

/* How much was blocked for the page in each tab. */
typedef struct Tally {
    unsigned blocked, told;
    int whats;
    What *what;
    /* The addresses so far, hashed: Chromium asks for one ahead of time, and again when the
     * page comes to it. That is one thing blocked, not two. */
    int seen, room;
    UINT64 *urls;
} Tally;

typedef struct Count {
    struct Count *next;
    int id;
    unsigned key;
    Tally now;
    /* A new page's requests can be here before its load event: they count for `coming` too
     * once its answer came, and that is `now` from the event on. */
    int answered;
    Tally coming;
} Count;

static Count *counts;
static int reporting;

void guard_lists(const char *dir)
{
    char path[MAX_PATH + 16];
    snprintf(path, sizeof path, "%s\\ADBLOCK.TXT", dir);
    HANDLE h = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    DWORD n = h == INVALID_HANDLE_VALUE ? 0 : GetFileSize(h, NULL), got = 0;
    char *b = n && n != INVALID_FILE_SIZE ? malloc(n) : NULL;
    ULONGLONG t = GetTickCount64();
    snprintf(path, sizeof path, "%s\\ADBLOCK.DLL", dir);
    HMODULE m = b ? LoadLibraryA(path) : NULL;
    int (*start)(const char *, size_t) = m ? (void *)GetProcAddress(m, "adblock_start") : NULL;
    if (start && ReadFile(h, b, n, &got, NULL) && start(b, got)) {
        blocks = (void *)GetProcAddress(m, "adblock_blocks");
        hides = (void *)GetProcAddress(m, "adblock_hides");
        give_back = (void *)GetProcAddress(m, "adblock_free");
        log_line("ad lists: %lu KB, ready in %llu ms", got >> 10, GetTickCount64() - t);
    } else {
        log_line("no ad lists (ADBLOCK.TXT and ADBLOCK.DLL): ads aren't blocked");
    }
    free(b);
    if (h != INVALID_HANDLE_VALUE)
        CloseHandle(h);
}

/* Chromium's kinds of requests, by adblock's names. NULL: never blocked. */
static const char *kind_of(cef_resource_type_t t)
{
    switch (t) {
    case RT_MAIN_FRAME:
    case RT_NAVIGATION_PRELOAD_MAIN_FRAME:
        return NULL;
    case RT_SUB_FRAME:
    case RT_NAVIGATION_PRELOAD_SUB_FRAME:
        return "sub_frame";
    case RT_STYLESHEET: return "stylesheet";
    case RT_SCRIPT:
    case RT_WORKER:
    case RT_SHARED_WORKER:
    case RT_SERVICE_WORKER:
        return "script";
    case RT_IMAGE:
    case RT_FAVICON:
        return "image";
    case RT_FONT_RESOURCE: return "font";
    case RT_OBJECT:
    case RT_PLUGIN_RESOURCE:
        return "object";
    case RT_MEDIA: return "media";
    case RT_XHR: return "xhr";
    case RT_PING: return "ping";
    case RT_CSP_REPORT: return "csp_report";
    default: return "other";
    }
}

/* (All these with `lock` held.) */
static void count_none(Tally *c)
{
    for (What *w; (w = c->what); free(w))
        c->what = w->next;
    free(c->urls);
    *c = (Tally){ 0 };
}

/* One more, from `host`. */
static void count_one(Tally *c, UINT64 url, const char *host, const char *kind)
{
    What *w = c->what;
    for (int i = 0; i < c->seen; i++)
        if (c->urls[i] == url)
            return;
    if (c->seen == c->room && c->room < SEEN) {
        int room = c->room ? c->room * 2 : 64;
        UINT64 *more = realloc(c->urls, room * sizeof *more);
        if (more) {
            c->urls = more;
            c->room = room;
        }
    }
    if (c->seen < c->room)
        c->urls[c->seen++] = url;
    c->blocked++;
    while (w && (w->kind != kind || strcmp(w->host, host)))
        w = w->next;
    if (!w && c->whats < WHATS && (w = calloc(1, sizeof *w))) {
        w->kind = kind;
        strcpy(w->host, host);
        w->next = c->what;
        c->what = w;
        c->whats++;
    }
    if (w)
        w->n++;
}

/* The browser hears what is new. */
static void count_tell(Count *c)
{
    if (c->now.told == c->now.blocked)
        return;
    for (What *w = c->now.what; w; w = w->next)
        if (w->told != w->n) {
            w->told = w->n;
            tell(NULL, "stopped %u %u %s %s", c->key, w->n, w->kind, w->host);
        }
    c->now.told = c->now.blocked;
    tell(NULL, "blocked %u %u", c->key, c->now.blocked);
}

static int CEF_CALLBACK answer(cef_resource_request_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_request_t *q, cef_response_t *r)
{
    (void)s;
    if (b && q->get_resource_type(q) == RT_MAIN_FRAME) {
        int id = b->get_identifier(b);
        EnterCriticalSection(&lock);
        for (Count *c = counts; c; c = c->next)
            if (c->id == id) {
                count_none(&c->coming);
                c->answered = 1;
            }
        LeaveCriticalSection(&lock);
    }
    DROP(b);
    DROP(f);
    DROP(q);
    DROP(r);
    return 0;
}

static cef_return_value_t CEF_CALLBACK before_load(cef_resource_request_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_request_t *q, cef_callback_t *cb)
{
    const char *kind = kind_of(q->get_resource_type(q));
    char host[HOST] = "";
    UINT64 hash = 14695981039346656037ull; /* (FNV-1a) */
    int no = 0;
    (void)s;
    if (kind && blocks) {
        cef_frame_t *m = b ? b->get_main_frame(b) : NULL;
        char *page = m ? utf8_of(m->get_url(m)) : utf8(NULL);
        DROP(m);
        if (!*page) { /* (Not a tab's own: a service worker.) */
            free(page);
            page = utf8_of(q->get_first_party_for_cookies(q));
        }
        if (rule_for(page).level) {
            char *url = utf8_of(q->get_url(q)), *how = utf8_of(q->get_method(q));
            no = blocks(url, page, kind, how);
            if (no) {
                host_of(url, host);
                for (const char *u = url; *u; u++)
                    hash = (hash ^ (unsigned char)*u) * 1099511628211ull;
            }
            free(url);
            free(how);
        }
        free(page);
    }
    if (no && b) {
        int id = b->get_identifier(b), first = 0;
        EnterCriticalSection(&lock);
        for (Count *c = counts; c; c = c->next)
            if (c->id == id) {
                count_one(&c->now, hash, host, kind);
                if (c->answered)
                    count_one(&c->coming, hash, host, kind);
                first = !reporting;
                reporting = 1;
            }
        LeaveCriticalSection(&lock);
        /* (Pages ask for many at once: told together.) */
        if (first)
            cef_post_delayed_task(TID_UI, &report, 400);
    }
    DROP(b);
    DROP(f);
    DROP(q);
    DROP(cb);
    return no ? RV_CANCEL : RV_CONTINUE;
}

static void CEF_CALLBACK do_report(cef_task_t *s)
{
    (void)s;
    EnterCriticalSection(&lock);
    reporting = 0;
    for (Count *c = counts; c; c = c->next)
        count_tell(c);
    LeaveCriticalSection(&lock);
}

static cef_resource_request_handler_t *CEF_CALLBACK worker_requests(cef_request_context_handler_t *s, cef_browser_t *b, cef_frame_t *f, cef_request_t *q, int navigation, int save, const cef_string_t *from, int *no)
{
    (void)s, (void)navigation, (void)save, (void)from, (void)no;
    DROP(b);
    DROP(f);
    DROP(q);
    return &guard_requests;
}

/* A script that puts `css` on a page. (Pages can't forbid sheets made this way.) */
static char *sheet(const char *css, size_t n)
{
    static const char head[] = "(()=>{try{const s=new CSSStyleSheet();s.replaceSync(\"", tail[] = "\");document.adoptedStyleSheets=[...document.adoptedStyleSheets,s]}catch(e){}})()";
    char *r = malloc(sizeof head + sizeof tail + n * 4), *o = r;
    if (!r)
        return NULL;
    o += sprintf(o, "%s", head);
    for (size_t i = 0; i < n; i++) {
        unsigned char c = css[i];
        if (c == '"' || c == '\\')
            o += sprintf(o, "\\%c", c);
        else if (c < ' ')
            o += sprintf(o, "\\x%02x", c);
        else
            *o++ = c;
    }
    strcpy(o, tail);
    return r;
}

static void run(cef_frame_t *f, const char *script)
{
    cef_string_t s = wide(script), none = { 0 };
    f->execute_java_script(f, &s, &none, 0);
    cef_string_clear(&s);
}

void guard_loading(Tab *t, cef_frame_t *f)
{
    char *u = utf8_of(f->get_url(f)), *page = page_url(t);
    Rule r = rule_for(page);
    if (f->is_main(f)) {
        EnterCriticalSection(&lock);
        for (Count *c = counts; c; c = c->next)
            if (c->id == t->id) {
                count_none(&c->now);
                c->now = c->coming;
                c->coming = (Tally){ 0 };
                c->answered = 0;
                tell(NULL, "blocked %u 0", c->key);
                count_tell(c);
            }
        LeaveCriticalSection(&lock);
        t->sound = t->typed = t->scroll = 0;
        darken(t, r.dark);
    }
    size_t n = 0;
    char *css = hides && r.level && !strncmp(u, "http", 4) ? hides(u, &n) : NULL;
    if (css) {
        char *js = sheet(css, n);
        if (js)
            run(f, js);
        free(js);
        give_back(css, n);
    }
    free(u);
    free(page);
}

void guard_loaded(Tab *t)
{
    if (!t->scroll_to)
        return;
    char js[60];
    cef_frame_t *f = t->browser->get_main_frame(t->browser);
    sprintf(js, "scrollTo(0,%d)", t->scroll_to);
    t->scroll_to = 0;
    if (f)
        run(f, js);
    DROP(f);
}

/* ---- Forgetting sites --------------------------------------------------------------------------- */

/* Clear what sites without an open tab left, where the rules say so. The number of the last
 * question to Chromium, 0 when there was nothing to do. */
static int forget(Tab *by)
{
    int last = 0;
    EnterCriticalSection(&lock);
    for (Rule *o = rules; o; o = o->next) {
        if (!o->forget || open_on(o->host))
            continue;
        for (int way = 0; way < 4; way++) {
            char u[HOST + 16];
            snprintf(u, sizeof u, "%s://%s%s", way & 1 ? "http" : "https", way & 2 ? "www." : "", o->host);
            cef_dictionary_value_t *d = cef_dictionary_value_create();
            cef_string_t m = wide("Storage.clearDataForOrigin"), k = wide("origin"), v = wide(u), k2 = wide("storageTypes"), v2 = wide("all");
            d->set_string(d, &k, &v);
            d->set_string(d, &k2, &v2);
            int n = by->host->execute_dev_tools_method(by->host, 0, &m, d);
            last = n ? n : last;
            cef_string_clear(&m);
            cef_string_clear(&k);
            cef_string_clear(&v);
            cef_string_clear(&k2);
            cef_string_clear(&v2);
        }
    }
    LeaveCriticalSection(&lock);
    if (last)
        sweep_cookies();
    return last;
}

static void end(Tab *t)
{
    t->last_message = 0;
    t->host->close_browser(t->host, 1);
}

void guard_close(Tab *t)
{
    if (t->closing)
        return;
    t->closing = 1;
    if (!t->secret && (t->last_message = forget(t)))
        cef_post_delayed_task(TID_UI, &late, 2000);
    else
        end(t);
}

void guard_close_all(void)
{
    Tab *one = NULL;
    for (Tab *t = tabs; t; t = t->next)
        if (!t->closing) {
            t->closing = 2;
            one = t->secret ? one : t;
        }
    if (one && (one->last_message = forget(one)))
        cef_post_delayed_task(TID_UI, &late, 2000);
    /* (Each tab leaves the list as it closes, which may be at once.) */
    for (Tab *t = tabs, *next; t; t = next) {
        next = t->next;
        if (t->closing == 2 && !t->last_message)
            end(t);
    }
}

static void CEF_CALLBACK answered(cef_dev_tools_message_observer_t *s, cef_browser_t *b, int message, int ok, const void *result, size_t n)
{
    Tab *t = of(b);
    (void)s;
    if (t && ok && message == t->adless_asked) { /* {"identifier":"1"} */
        char r[80];
        snprintf(r, sizeof r, "%.*s", (int)n, (const char *)result);
        sscanf(r, "{\"identifier\":\"%39[^\"]", t->adless_id);
        if (!t->adless) { /* Turned off in the meantime. */
            t->adless = 1;
            adless(t, 0);
        }
    }
    if (t && t->side_asked && message == t->side_asked) { /* {"result":{"type":"boolean","value":true}} */
        char r[120];
        t->side_asked = 0;
        snprintf(r, sizeof r, "%.*s", (int)n, (const char *)result);
        tell(NULL, "side %u %d", t->key, ok && strstr(r, "\"value\":true") != NULL);
    }
    if (t && t->last_message && message == t->last_message)
        end(t);
}

/* No answer came: closed all the same. */
static void CEF_CALLBACK do_late(cef_task_t *s)
{
    (void)s;
    for (Tab *t = tabs, *next; t; t = next) {
        next = t->next;
        if (t->last_message)
            end(t);
    }
}

/* ---- Sleep ------------------------------------------------------------------------------------------ */

static int looking;

static void freeze(Tab *t, int on)
{
    if (t->frozen == on)
        return;
    t->frozen = on;
    cef_dictionary_value_t *d = cef_dictionary_value_create();
    cef_string_t m = wide("Page.setWebLifecycleState"), k = wide("state"), v = wide(on ? "frozen" : "active");
    d->set_string(d, &k, &v);
    t->host->execute_dev_tools_method(t->host, 0, &m, d);
    cef_string_clear(&m);
    cef_string_clear(&k);
    cef_string_clear(&v);
}

/* Below this memory is low: the kernel's own mark (src/memkeep.rs), an eighth of it all. */
static ULONGLONG low_memory(const MEMORYSTATUSEX *m)
{
#ifdef LOW_MEMORY
    return LOW_MEMORY;
#endif
    return min(max(m->ullTotalPhys / 8, 256ull << 20), 1024ull << 20);
}

static void CEF_CALLBACK do_look(cef_task_t *s)
{
    ULONGLONG now = GetTickCount64();
    MEMORYSTATUSEX m = { .dwLength = sizeof m };
    Tab *oldest = NULL;
    int more = 0;
    (void)s;
    looking = 0;
    ULONGLONG low = GlobalMemoryStatusEx(&m) ? low_memory(&m) : 0;
    int is_low = m.ullAvailPhys < low;
    ULONGLONG after = m.ullAvailPhys < low / 2 ? 0 : CLOSE_AFTER;
    for (Tab *t = tabs; t; t = t->next) {
        if (t->slot >= 0 || t->closing)
            continue;
        more = 1;
        if (t->pinned || t->sound || t->loading)
            continue;
        if (now - t->hidden >= SLEEP_AFTER)
            freeze(t, 1);
        char *u = page_url(t);
        int kept = t->typed || rule_for(u).forget; /* (Closing would clear the site.) */
        free(u);
        if (!kept && now - t->hidden >= after && (!oldest || t->hidden < oldest->hidden))
            oldest = t;
    }
    /* One at a time: the next look sees what it gave. */
    if (oldest && is_low) {
        log_line("%llu MB free: a tab out of sight for %llu s closed until it is needed", m.ullAvailPhys >> 20, (now - oldest->hidden) / 1000);
        tell(NULL, "asleep %u %d", oldest->key, oldest->scroll);
        oldest->closing = 1;
        end(oldest);
    }
    if (more && !looking) {
        looking = 1;
        cef_post_delayed_task(TID_UI, &look, is_low ? LOOK_LOW : LOOK_EVERY);
    }
}

void guard_hidden(Tab *t)
{
    t->hidden = GetTickCount64();
    if (!looking) {
        looking = 1;
        cef_post_delayed_task(TID_UI, &look, LOOK_EVERY);
    }
}

void guard_shown(Tab *t) { freeze(t, 0); }

/* ---- Start -------------------------------------------------------------------------------------------- */

void guard_opened(Tab *t)
{
    t->hears = t->host->add_dev_tools_message_observer(t->host, &answers);
    devtools(t, "Page.enable", NULL, NULL); /* (Without it scripts aren't put in.) */
    adless(t, skip_ads);
    Count *c = calloc(1, sizeof *c);
    if (!c)
        return;
    c->id = t->id;
    c->key = t->key;
    EnterCriticalSection(&lock);
    c->next = counts;
    counts = c;
    LeaveCriticalSection(&lock);
}

void guard_closed(Tab *t)
{
    DROP(t->hears);
    EnterCriticalSection(&lock);
    for (Count **at = &counts, *c; (c = *at); at = &c->next)
        if (c->id == t->id) {
            *at = c->next;
            count_none(&c->now);
            count_none(&c->coming);
            free(c);
            break;
        }
    LeaveCriticalSection(&lock);
}

void guard_start(void)
{
    InitializeCriticalSection(&lock);
    OURS(guard_requests);
    OURS(guard_context);
    OURS(look);
    OURS(report);
    OURS(late);
    OURS(cookies);
    OURS(answers);
    guard_requests.on_before_resource_load = before_load;
    guard_requests.on_resource_response = answer;
    guard_context.get_resource_request_handler = worker_requests;
    look.execute = do_look;
    report.execute = do_report;
    late.execute = do_late;
    cookies.visit = cookie;
    answers.on_dev_tools_method_result = answered;
}
