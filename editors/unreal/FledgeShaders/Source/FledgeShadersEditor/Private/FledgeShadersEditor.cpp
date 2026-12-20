#include "CoreMinimal.h"
#include "DesktopPlatformModule.h"
#include "Framework/Application/SlateApplication.h"
#include "Framework/Commands/UIAction.h"
#include "HAL/FileManager.h"
#include "HAL/PlatformProcess.h"
#include "HAL/PlatformMisc.h"
#include "IDesktopPlatform.h"
#include "Interfaces/IPluginManager.h"
#include "Misc/FileHelper.h"
#include "Misc/MessageDialog.h"
#include "Misc/Paths.h"
#include "Misc/ScopeExit.h"
#include "Modules/ModuleManager.h"
#include "ToolMenus.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/Input/SEditableTextBox.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/SWindow.h"

namespace FledgeShaders
{
static bool IsEntry(const FString& Name)
{
    if (Name.IsEmpty() || Name.Len() > 128) return false;
    for (int32 I = 0; I < Name.Len(); ++I)
    {
        const TCHAR C = Name[I];
        if ((C >= 'A' && C <= 'Z') || (C >= 'a' && C <= 'z') || C == '_') continue;
        if (I == 0 || C < '0' || C > '9') return false;
    }
    return true;
}

static bool IsSafePath(const FString& Path)
{
    return !Path.IsEmpty() && !FPaths::IsRelative(Path) && !Path.Contains(TEXT("\""))
        && !Path.Contains(TEXT("\r")) && !Path.Contains(TEXT("\n"));
}

// The current HLSL backend can return the whole file even for an unknown --entry.
static bool IsSingleCompute(const FString& Hlsl, const FString& Entry)
{
    TArray<FString> Lines;
    Hlsl.ParseIntoArrayLines(Lines);
    int32 Entries = 0;
    bool bMatch = false;
    for (const FString& Line : Lines)
    {
        if (Line.StartsWith(TEXT("// ")) && Line.Contains(TEXT(": dxc ")))
        {
            ++Entries;
            bMatch = Line.Contains(TEXT(" -T cs_"), ESearchCase::CaseSensitive)
                && Line.EndsWith(TEXT(" -E ") + Entry, ESearchCase::CaseSensitive);
        }
    }
    return Entries == 1 && bMatch && Hlsl.Contains(TEXT("[numthreads("), ESearchCase::CaseSensitive)
        && Hlsl.Contains(TEXT("void ") + Entry + TEXT("("), ESearchCase::CaseSensitive);
}

static FString Generate(const FString& Input, const FString& Entry)
{
    const FString Bin = FPlatformMisc::GetEnvironmentVariable(TEXT("FLEDGE_BIN"));
    if (!IsSafePath(Bin) || !FPaths::FileExists(Bin))
        return TEXT("Set FLEDGE_BIN to the absolute path of a trusted Fledge executable and restart the editor.");
#if PLATFORM_WINDOWS
    if (!FPaths::GetExtension(Bin).Equals(TEXT("exe"), ESearchCase::IgnoreCase))
        return TEXT("FLEDGE_BIN must point to an .exe file.");
#endif
    if (!IsEntry(Entry)) return TEXT("Enter a compute entry name such as scale.");
    if (!IsSafePath(Input) || !FPaths::FileExists(Input) || !FPaths::GetExtension(Input).Equals(TEXT("fdg"), ESearchCase::IgnoreCase))
        return TEXT("Choose an existing .fdg file.");
    const TSharedPtr<IPlugin> Plugin = IPluginManager::Get().FindPlugin(TEXT("FledgeShaders"));
    if (!Plugin.IsValid()) return TEXT("FledgeShaders is unavailable.");

    const FString Dir = FPaths::ConvertRelativePathToFull(Plugin->GetBaseDir() / TEXT("Shaders/Private"));
    const FString Temp = Dir / (TEXT("FledgeTemp_") + FGuid::NewGuid().ToString(EGuidFormats::Digits) + TEXT(".tmp"));
    const FString Name = TEXT("Fledge_") + Entry + TEXT(".usf");
    const FString Output = Dir / Name;
    if (!IsSafePath(Temp) || !FPaths::DirectoryExists(Dir))
        return TEXT("Check the installed plugin's Shaders/Private directory.");
    const FString Prompt = FString::Printf(TEXT("Run this compiler?\n%s\n\nInput: %s\nCompute: %s\n%s: %s"),
        *Bin, *Input, *Entry, FPaths::FileExists(Output) ? TEXT("Replace") : TEXT("Create"), *Output);
    if (FMessageDialog::Open(EAppMsgType::YesNo, FText::FromString(Prompt)) != EAppReturnType::Yes)
        return FString();

    // No interpreter, project executable discovery, or automatic compilation on startup.
    ON_SCOPE_EXIT { IFileManager::Get().Delete(*Temp, false, false, true); };
    const FString Args = FString::Printf(TEXT("shader \"%s\" --target hlsl --entry %s -o \"%s\""), *Input, *Entry, *Temp);
    FString StdOut, StdErr;
    int32 ExitCode = -1;
    if (!FPlatformProcess::ExecProcess(*Bin, *Args, &ExitCode, &StdOut, &StdErr) || ExitCode != 0)
        return FString::Printf(TEXT("Fledge failed (%d).\n%s\n%s"), ExitCode, *StdErr.Left(2000), *StdOut.Left(2000));

    FString Hlsl;
    if (!FFileHelper::LoadFileToString(Hlsl, *Temp) || !IsSingleCompute(Hlsl, Entry))
        return TEXT("Expected exactly one compute shader matching the requested entry. Check the Fledge source and entry name.");
    Hlsl = TEXT("#include \"/FledgeShaders/Private/FledgePlatform.ush\"\n") + Hlsl;
    if (!FFileHelper::SaveStringToFile(Hlsl, *Temp, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM)
        || !IFileManager::Get().Move(*Output, *Temp, true, false))
        return TEXT("Cannot save the generated .usf. Check write access to the plugin's Shaders/Private directory.");
    return TEXT("Generated ") + Output + TEXT("\n\nVirtual path: /FledgeShaders/Private/") + Name + TEXT("\nEntry: ") + Entry;
}

static void SelectFile()
{
    IDesktopPlatform* Desktop = FDesktopPlatformModule::Get();
    if (!Desktop) return;
    TArray<FString> Files;
    void* Parent = FSlateApplication::Get().FindBestParentWindowHandleForDialogs(nullptr);
    if (!Desktop->OpenFileDialog(Parent, TEXT("Select a Fledge compute shader"), FPaths::ProjectDir(),
        TEXT(""), TEXT("Fledge shader (*.fdg)|*.fdg"), EFileDialogFlags::None, Files) || Files.Num() != 1) return;

    TSharedPtr<SEditableTextBox> NameBox;
    FString Entry;
    TSharedRef<SWindow> Dialog = SNew(SWindow)
        .Title(NSLOCTEXT("FledgeShaders", "EntryTitle", "Compute entry point"))
        .ClientSize(FVector2D(360, 96)).SupportsMaximize(false).SupportsMinimize(false);
    Dialog->SetContent(
        SNew(SVerticalBox)
        + SVerticalBox::Slot().AutoHeight().Padding(10)
        [
            SAssignNew(NameBox, SEditableTextBox).Text(FText::FromString(TEXT("scale")))
        ]
        + SVerticalBox::Slot().AutoHeight().Padding(10, 0).HAlign(HAlign_Right)
        [
            SNew(SButton).Text(NSLOCTEXT("FledgeShaders", "Review", "Review generation"))
            .OnClicked_Lambda([&Dialog, &NameBox, &Entry]()
            {
                Entry = NameBox->GetText().ToString().TrimStartAndEnd();
                Dialog->RequestDestroyWindow();
                return FReply::Handled();
            })
        ]);
    FSlateApplication::Get().AddModalWindow(Dialog, nullptr);
    if (Entry.IsEmpty()) return;
    const FString Message = Generate(FPaths::ConvertRelativePathToFull(Files[0]), Entry);
    if (!Message.IsEmpty()) FMessageDialog::Open(EAppMsgType::Ok, FText::FromString(Message));
}
}

class FFledgeShadersEditorModule final : public IModuleInterface
{
public:
    void StartupModule() override
    {
        UToolMenus::RegisterStartupCallback(FSimpleMulticastDelegate::FDelegate::CreateRaw(this, &FFledgeShadersEditorModule::RegisterMenus));
    }

    void ShutdownModule() override
    {
        UToolMenus::UnRegisterStartupCallback(this);
        UToolMenus::UnregisterOwner(this);
    }

private:
    void RegisterMenus()
    {
        FToolMenuOwnerScoped Owner(this);
        UToolMenu* Menu = UToolMenus::Get()->ExtendMenu(TEXT("LevelEditor.MainMenu.Tools"));
        FToolMenuSection& Section = Menu->FindOrAddSection(TEXT("FledgeShaders"));
        Section.AddMenuEntry(TEXT("FledgeGenerateCompute"),
            NSLOCTEXT("FledgeShaders", "Generate", "Generate Fledge Compute Shader..."),
            NSLOCTEXT("FledgeShaders", "Tooltip", "Choose an .fdg source and generate an Unreal .usf file."),
            FSlateIcon(), FUIAction(FExecuteAction::CreateStatic(&FledgeShaders::SelectFile)));
    }
};

IMPLEMENT_MODULE(FFledgeShadersEditorModule, FledgeShadersEditor)

#if WITH_DEV_AUTOMATION_TESTS
#include "Misc/AutomationTest.h"

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FFledgeShaderInputTest, "Fledge.Shaders.ComputeInput",
    EAutomationTestFlags::EditorContext | EAutomationTestFlags::EngineFilter)

bool FFledgeShaderInputTest::RunTest(const FString& Parameters)
{
    using namespace FledgeShaders;
    const FString Sample = TEXT("// scale: dxc -HV 2018 -T cs_6_0 -E scale\n[numthreads(4, 1, 1)]\nvoid scale() {}\n");
    TestTrue(TEXT("identifier"), IsEntry(TEXT("Scale_2")));
    TestFalse(TEXT("invalid entry"), IsEntry(TEXT("scale -o another")));
    TestFalse(TEXT("quoted path"), IsSafePath(TEXT("/tmp/source\".fdg")));
    TestFalse(TEXT("relative executable"), IsSafePath(TEXT("fledge")));
    TestTrue(TEXT("one compute"), IsSingleCompute(Sample, TEXT("scale")));
    TestFalse(TEXT("wrong case"), IsSingleCompute(Sample, TEXT("Scale")));
    TestFalse(TEXT("unknown entry"), IsSingleCompute(Sample, TEXT("missing")));
    TestFalse(TEXT("multiple entries"), IsSingleCompute(Sample + Sample, TEXT("scale")));
    TestFalse(TEXT("wrong stage"), IsSingleCompute(Sample.Replace(TEXT("cs_"), TEXT("ps_")), TEXT("scale")));
    return true;
}
#endif
