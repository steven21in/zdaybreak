/* What runs in YouTube's pages before their own scripts (guard.c puts it there): `youtube` in
 * all of them, for videos that play smoothly, and `youtube_ads` only if the person has turned
 * on that YouTube's video ads are skipped (it is off at first). Neither may contain comments.
 *
 * `youtube` has the player leave out what this processor can't decode in time without help from
 * the graphics chip: 1080p at 30 pictures a second in VP9 takes about half a core, but twice
 * as many pictures, more points, or AV1 (made for processors with AVX2) too much. Small AV1
 * stays, for a video that has nothing else.
 *
 * The coloured glow around a video on a dark page goes too: a blurred picture of the film the
 * size of the page, many times a second, brings the video itself to a halt here.
 *
 * And it tells the log when a video stops or goes on, and why (no names or addresses): also
 * when YouTube's player gives up by itself, with how far it was, the size of the last answers
 * from the video servers (tiny ones: they hold the video back). */
#define SCRIPT(...) #__VA_ARGS__
static const char youtube[] = SCRIPT(
(() => {
    if (!/(^|\\.)youtube(-nocookie)?\\.com$/.test(location.hostname)) return;

    const heavy = (type, w, h, fps) => {
        const n = k => +(new RegExp(k + '=(\\d+)').exec(type) || [])[1] || 0;
        h = Math.min(w || n('width') || 1e9, h || n('height') || 1e9);
        fps = fps || n('framerate');
        if (h === 1e9) h = 0;
        return h > 1080 || (h > 480 && (fps > 31 || /av01/.test(type)));
    };
    const wrap = (o, name, f) => {
        if (o && o[name]) o[name] = new Proxy(o[name], { apply: f });
    };
    wrap(window.MediaSource, 'isTypeSupported', (f, s, a) => !heavy(String(a[0])) && Reflect.apply(f, s, a));
    wrap(window.MediaCapabilities && MediaCapabilities.prototype, 'decodingInfo', (f, s, a) => {
        const v = a[0] && a[0].video;
        const r = Reflect.apply(f, s, a);
        return v && heavy(String(v.contentType), v.width, v.height, +v.framerate)
            ? r.then(i => ({ ...i, supported: false, smooth: false, powerEfficient: false })) : r;
    });

    try {
        const s = new CSSStyleSheet();
        s.replaceSync('#cinematics, #cinematics-container { display: none !important }');
        document.adoptedStyleSheets = [...document.adoptedStyleSheets, s];
    } catch (e) {}

    let got = [];
    try {
        new PerformanceObserver(l => {
            for (const e of l.getEntries())
                if (/\\/videoplayback/.test(e.name)) got = [...got.slice(-5), e.responseStatus + ':' + Math.round(e.transferSize / 1024)];
        }).observe({ type: 'resource', buffered: true });
    } catch (e) {}
    const kind = () => {
        try {
            return String(document.querySelector('#movie_player').getStatsForNerds().codecs).split('.')[0];
        } catch (e) {
            return '?';
        }
    };

    let was = 'none';
    let far = 0;
    let gone = false;
    let at = 0;
    let still = 0;
    setInterval(() => {
        const v = document.querySelector('.html5-main-video, video');
        if (!v) return;
        const box = document.querySelector('.html5-video-player .ytp-error');
        const over = !!box && box.offsetHeight > 0;
        if (over && !gone)
            console.info('zarus-video given up by the player after ' + far.toFixed(1) + ' s, last answers (status:KB) ' + (got.join(' ') || 'none'));
        gone = over;
        far = v.currentTime || (v.readyState ? 0 : far);
        still = v.currentTime === at ? still + 1 : 0;
        at = v.currentTime;
        const now = v.error ? 'failed' : v.ended ? 'ended' : v.paused ? 'paused' : still > 2 ? 'waits' : 'plays';
        if (now === was) return;
        was = now;
        let ahead = 0;
        for (let i = 0; i < v.buffered.length; i++)
            if (v.buffered.start(i) <= at + 0.1 && v.buffered.end(i) > at) ahead = v.buffered.end(i) - at;
        console.info('zarus-video ' + now + ' at ' + at.toFixed(1) + ' s, ' + ahead.toFixed(1) + ' s ahead, ready ' + v.readyState
            + ', network ' + v.networkState + ', ' + v.videoWidth + 'x' + v.videoHeight + ' ' + kind()
            + ', ' + v.getVideoPlaybackQuality().droppedVideoFrames + ' of ' + v.getVideoPlaybackQuality().totalVideoFrames + ' dropped, error ' + (v.error ? v.error.code : 0)
            + ', online ' + navigator.onLine + (document.querySelector('#cinematics canvas') ? ', glow left out' : ''));
    }, 1000);
})()
);

/* YouTube sends its video ads from the same servers as the videos, so no address tells them
 * apart: they are taken out of the player's instructions instead. An ad that gets through all
 * the same is skipped to its end, so that the player never waits on one.
 *
 * It may be put in twice (guard.c), and works once.
 *
 * A page that Chromium kept in memory and brings back (Back) loads again, because this may
 * have been turned off since. */
static const char youtube_ads[] = SCRIPT(
(() => {
    if (!/(^|\\.)youtube(-nocookie)?\\.com$/.test(location.hostname)) return;
    const had = Object.getOwnPropertyDescriptor(window, 'ytInitialPlayerResponse');
    if (had && had.get) return;
    addEventListener('pageshow', e => { if (e.persisted) location.reload(); });

    const wrap = (o, name, f) => {
        if (o && o[name]) o[name] = new Proxy(o[name], { apply: f });
    };
    const ads = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
    const clean = o => {
        for (const r of Array.isArray(o) ? o : [o])
            for (const p of [r, r && r.playerResponse])
                if (p && typeof p === 'object')
                    for (const k of ads)
                        if (k in p) delete p[k];
        return o;
    };
    wrap(JSON, 'parse', (f, s, a) => clean(Reflect.apply(f, s, a)));
    wrap(Response.prototype, 'json', (f, s, a) => Reflect.apply(f, s, a).then(clean));
    let first;
    Object.defineProperty(window, 'ytInitialPlayerResponse', {
        configurable: true, enumerable: true, get: () => first, set: v => { first = clean(v); }
    });

    setInterval(() => {
        const p = document.querySelector('.html5-video-player.ad-showing');
        if (!p) return;
        const v = p.querySelector('video');
        if (v && v.duration > 0 && isFinite(v.duration) && v.currentTime < v.duration - 0.1) v.currentTime = v.duration;
        const b = p.querySelector('[class*="ytp-ad-skip-button"], [class*="ytp-skip-ad-button"]');
        if (b) b.click();
    }, 300);
})()
);
