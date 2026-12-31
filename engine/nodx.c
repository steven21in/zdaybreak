/* Direct3D isn't there. Chromium's drawing process asks for it even when it is told to draw
 * with Vulkan: it wants a D3DCOMPILER_47.DLL to load, or it gives up, and asks DXGI for the
 * graphics cards. Wine's own dxgi.dll brings its Direct3D along, which needs OpenGL, and
 * crashes without it. This one file stands in for both and says no. */
#include <windows.h>

#define UNSUPPORTED ((HRESULT)0x887A0004) /* DXGI_ERROR_UNSUPPORTED */

__declspec(dllexport) HRESULT WINAPI CreateDXGIFactory(REFIID id, void **factory)
{
    (void)id;
    if (factory)
        *factory = NULL;
    return UNSUPPORTED;
}

__declspec(dllexport) HRESULT WINAPI CreateDXGIFactory1(REFIID id, void **factory)
{
    return CreateDXGIFactory(id, factory);
}

__declspec(dllexport) HRESULT WINAPI CreateDXGIFactory2(UINT flags, REFIID id, void **factory)
{
    (void)flags;
    return CreateDXGIFactory(id, factory);
}
