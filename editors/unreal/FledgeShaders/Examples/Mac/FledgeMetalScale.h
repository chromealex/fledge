// macOS example. Keep the native call independent of UE types and the renderer.
#pragma once

#include <array>
#include <dlfcn.h>
#include <memory>
#include <string>

namespace FledgeMetalExample
{
extern "C"
{
    using FCreate = void*();
    using FFree = void(void*);
    using FPrepare = int(void*, const char*, const char*, char*, int);
    using FRun = int(void*, float*, int, int);
}

struct FNativeResult
{
    std::array<float, 4> Values = {1.f, 2.f, 3.f, 4.f};
    std::string Error;
    bool bReusedPipeline = false;
};

// One worker owns the library reference, context, source and buffer for the entire call.
inline FNativeResult RunScale(const char* AbsoluteLibrary, const char* Source)
{
    FNativeResult Result;
    if (!AbsoluteLibrary || AbsoluteLibrary[0] != '/' || !Source || !*Source)
    {
        Result.Error = "Pass an absolute library path and a nonempty Fledge source string.";
        return Result;
    }
    std::unique_ptr<void, decltype(&dlclose)> Library(
        dlopen(AbsoluteLibrary, RTLD_NOW | RTLD_LOCAL | RTLD_FIRST), &dlclose);
    if (!Library)
    {
        const char* Reason = dlerror();
        Result.Error = Reason ? Reason : "Cannot open libFledgeMetal.dylib.";
        return Result;
    }

    auto Create = reinterpret_cast<FCreate*>(dlsym(Library.get(), "fdg_metal_create"));
    auto Free = reinterpret_cast<FFree*>(dlsym(Library.get(), "fdg_metal_free"));
    auto Prepare = reinterpret_cast<FPrepare*>(dlsym(Library.get(), "fdg_metal_prepare"));
    auto Run = reinterpret_cast<FRun*>(dlsym(Library.get(), "fdg_metal_run"));
    if (!Create || !Free || !Prepare || !Run)
    {
        Result.Error = "The library is missing a required Fledge Metal entry point.";
        return Result;
    }

    // Reverse destruction order guarantees that Free executes before dlclose on every return.
    std::unique_ptr<void, FFree*> Context(Create(), Free);
    if (!Context)
    {
        Result.Error = "Cannot create a Metal device or command queue.";
        return Result;
    }
    char Error[2048] = {};
    // The second prepare illustrates reuse within the same context. Only one dispatch follows.
    for (int Pass = 0; Pass < 2; ++Pass)
    {
        const int Status = Prepare(Context.get(), Source, "scale", Error, sizeof(Error));
        if (Status != 1 && Status != 2)
        {
            Error[sizeof(Error) - 1] = 0;
            Result.Error = Error[0] ? Error : "Could not prepare scale.";
            return Result;
        }
        Result.bReusedPipeline = Status == 2;
    }
    if (Run(Context.get(), Result.Values.data(), 4, 4) != 1)
    {
        Result.Error = "Metal dispatch or readback failed.";
    }
    return Result;
}
}
