/* Windows' "file operation" object, as far as Chromium uses it: moving a finished
 * download to its name. Wine has no such object, so this program offers its own: its
 * registry names ENGINE.EXE as the place to get it, and COM asks DllGetClassObject below
 * as it would ask a DLL's. */
#define COBJMACROS
#include <initguid.h>
#include <windows.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <stdio.h>
#include "mover.h"

typedef struct {
    IFileOperation face;
    LONG refs;
    HRESULT result;
} Mover;

static HRESULT STDMETHODCALLTYPE query(IFileOperation *s, REFIID id, void **out)
{
    if (!IsEqualIID(id, &IID_IUnknown) && !IsEqualIID(id, &IID_IFileOperation)) {
        *out = NULL;
        return E_NOINTERFACE;
    }
    IFileOperation_AddRef(s);
    *out = s;
    return S_OK;
}

static ULONG STDMETHODCALLTYPE add(IFileOperation *s) { return InterlockedIncrement(&((Mover *)s)->refs); }

static ULONG STDMETHODCALLTYPE release(IFileOperation *s)
{
    LONG n = InterlockedDecrement(&((Mover *)s)->refs);
    if (!n)
        HeapFree(GetProcessHeap(), 0, s);
    return n;
}

static HRESULT STDMETHODCALLTYPE flags(IFileOperation *s, DWORD f)
{
    (void)s, (void)f;
    return S_OK;
}

/* Moves at once; `perform` says how it went. */
static HRESULT STDMETHODCALLTYPE move(IFileOperation *s, IShellItem *item, IShellItem *folder, LPCWSTR name, IFileOperationProgressSink *sink)
{
    Mover *m = (Mover *)s;
    LPWSTR from = NULL, dir = NULL;
    WCHAR to[MAX_PATH];
    HRESULT r = IShellItem_GetDisplayName(item, SIGDN_FILESYSPATH, &from);
    (void)sink;
    if (SUCCEEDED(r))
        r = IShellItem_GetDisplayName(folder, SIGDN_FILESYSPATH, &dir);
    if (SUCCEEDED(r) && _snwprintf(to, MAX_PATH - 1, L"%ls\\%ls", dir, name) < 0)
        r = HRESULT_FROM_WIN32(ERROR_FILENAME_EXCED_RANGE);
    to[MAX_PATH - 1] = 0;
    if (SUCCEEDED(r) && !MoveFileExW(from, to, MOVEFILE_REPLACE_EXISTING))
        r = HRESULT_FROM_WIN32(GetLastError());
    CoTaskMemFree(from);
    CoTaskMemFree(dir);
    if (FAILED(r))
        m->result = r;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE perform(IFileOperation *s) { return ((Mover *)s)->result; }

static HRESULT STDMETHODCALLTYPE aborted(IFileOperation *s, BOOL *any)
{
    *any = FAILED(((Mover *)s)->result);
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE none(void) { return E_NOTIMPL; }
#define NONE (void *)none

static IFileOperationVtbl moves = {
    .QueryInterface = query, .AddRef = add, .Release = release, .Advise = NONE, .Unadvise = NONE, .SetOperationFlags = flags, .SetProgressMessage = NONE, .SetProgressDialog = NONE, .SetProperties = NONE,
    .SetOwnerWindow = NONE, .ApplyPropertiesToItem = NONE, .ApplyPropertiesToItems = NONE, .RenameItem = NONE, .RenameItems = NONE, .MoveItem = move, .MoveItems = NONE, .CopyItem = NONE, .CopyItems = NONE,
    .DeleteItem = NONE, .DeleteItems = NONE, .NewItem = NONE, .PerformOperations = perform, .GetAnyOperationsAborted = aborted,
};

/* ---- What makes them (one, for the whole program) ---- */

static HRESULT STDMETHODCALLTYPE f_query(IClassFactory *s, REFIID id, void **out)
{
    *out = IsEqualIID(id, &IID_IUnknown) || IsEqualIID(id, &IID_IClassFactory) ? s : NULL;
    return *out ? S_OK : E_NOINTERFACE;
}

static ULONG STDMETHODCALLTYPE f_ref(IClassFactory *s) { (void)s; return 2; }

static HRESULT STDMETHODCALLTYPE f_make(IClassFactory *s, IUnknown *outer, REFIID id, void **out)
{
    (void)s;
    *out = NULL;
    if (outer)
        return CLASS_E_NOAGGREGATION;
    Mover *m = HeapAlloc(GetProcessHeap(), 0, sizeof *m);
    if (!m)
        return E_OUTOFMEMORY;
    *m = (Mover){ { &moves }, 1, S_OK };
    HRESULT r = query(&m->face, id, out);
    release(&m->face);
    return r;
}

static HRESULT STDMETHODCALLTYPE f_lock(IClassFactory *s, BOOL on)
{
    (void)s, (void)on;
    return S_OK;
}

static IClassFactoryVtbl makes = { f_query, f_ref, f_ref, f_make, f_lock };
static IClassFactory factory = { &makes };

__declspec(dllexport) HRESULT WINAPI DllGetClassObject(REFCLSID c, REFIID id, void **out)
{
    *out = NULL;
    return IsEqualCLSID(c, &CLSID_FileOperation) ? f_query(&factory, id, out) : CLASS_E_CLASSNOTAVAILABLE;
}

__declspec(dllexport) HRESULT WINAPI DllCanUnloadNow(void) { return S_FALSE; }

void offer_mover(void)
{
    char path[MAX_PATH];
    HKEY k;
    /* The shell only works for someone who has a desktop folder. */
    SHGetFolderPathA(NULL, CSIDL_DESKTOPDIRECTORY | CSIDL_FLAG_CREATE, NULL, 0, path);
    GetModuleFileNameA(NULL, path, sizeof path);
    if (!RegCreateKeyA(HKEY_CLASSES_ROOT, "CLSID\\{3AD05575-8857-4850-9277-11B85BDB8E09}\\InprocServer32", &k)) {
        RegSetValueExA(k, NULL, 0, REG_SZ, (BYTE *)path, strlen(path) + 1);
        RegSetValueExA(k, "ThreadingModel", 0, REG_SZ, (BYTE *)"Both", 5);
        RegCloseKey(k);
    }
}
