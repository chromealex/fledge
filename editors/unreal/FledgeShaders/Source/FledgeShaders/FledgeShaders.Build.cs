using UnrealBuildTool;

public class FledgeShaders : ModuleRules
{
    public FledgeShaders(ReadOnlyTargetRules Target) : base(Target)
    {
        PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
        PrivateDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Projects", "RenderCore" });
    }
}
