#include "CoreMinimal.h"
#include "Interfaces/IPluginManager.h"
#include "Modules/ModuleManager.h"
#include "ShaderCore.h"

class FFledgeShadersModule final : public IModuleInterface
{
public:
    void StartupModule() override
    {
        const TSharedPtr<IPlugin> Plugin = IPluginManager::Get().FindPlugin(TEXT("FledgeShaders"));
        if (Plugin.IsValid())
        {
            AddShaderSourceDirectoryMapping(TEXT("/FledgeShaders"), Plugin->GetBaseDir() / TEXT("Shaders"));
        }
    }

    bool SupportsDynamicReloading() override { return false; }
};

IMPLEMENT_MODULE(FFledgeShadersModule, FledgeShaders)
