// Copy both example headers into a UE5 C++ module. No UObject, RHI or shell dependency.
#pragma once

#include "CoreMinimal.h"
#if PLATFORM_MAC
#include "Async/Async.h"
#include "Containers/StringConv.h"
#include "Misc/Paths.h"
#include "FledgeMetalScale.h"

namespace FledgeMetalExample
{
struct FScaleResult
{
    TArray<float> Values;
    FString Error;
    bool bReusedPipeline = false;
};

inline TFuture<FScaleResult> ScaleAsync(FString AbsoluteLibrary, FString Source)
{
    return Async(EAsyncExecution::ThreadPool,
        [Library = MoveTemp(AbsoluteLibrary), Code = MoveTemp(Source)]() -> FScaleResult
        {
            FScaleResult Out;
            if (FPaths::IsRelative(Library) || FPaths::GetCleanFilename(Library) != TEXT("libFledgeMetal.dylib"))
            {
                Out.Error = TEXT("Supply the absolute path of a trusted libFledgeMetal.dylib.");
                return Out;
            }
            const FTCHARToUTF8 PathBytes(*Library);
            const FTCHARToUTF8 SourceBytes(*Code);
            const FNativeResult Result = RunScale(
                reinterpret_cast<const char*>(PathBytes.Get()),
                reinterpret_cast<const char*>(SourceBytes.Get()));
            Out.Error = UTF8_TO_TCHAR(Result.Error.c_str());
            Out.bReusedPipeline = Result.bReusedPipeline;
            if (Result.Error.empty())
            {
                Out.Values.Append(Result.Values.data(), static_cast<int32>(Result.Values.size()));
            }
            return Out;
        });
}
}
#endif
