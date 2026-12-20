using UnrealBuildTool;

public class FledgeShadersEditor : ModuleRules
{
    public FledgeShadersEditor(ReadOnlyTargetRules Target) : base(Target)
    {
        PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
        PrivateDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Projects", "DesktopPlatform", "InputCore", "Slate", "SlateCore", "ToolMenus" });
    }
}
