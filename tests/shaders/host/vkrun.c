// A tiny Vulkan host for the shader tests: compute with buffers.
//
//   vkrun FILE.spv ENTRY GX GY GZ RES...    dispatches GX*GY*GZ workgroups
// RES, in the order of the bindings of ENTRY: buf:PATH, a uniform or storage buffer with the bytes of PATH, written back
// to PATH.out after the run. Besides:
//   data:PATH        a buffer that no binding has, only its address
//   addr:B:OFFSET:D  puts the address of the data buffer D into the buffer B at OFFSET (both count from 0)
// Exit code 77: no Vulkan device that can run it, with the reason on standard output.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vulkan/vulkan.h>

#define CHECK(x) do { VkResult r = (x); if (r) { fprintf(stderr, "vkrun: %s: %d\n", #x, r); exit(1); } } while (0)

static void *readAll(const char *path, size_t *n) {
    FILE *f = fopen(path, "rb");
    if (!f) { fprintf(stderr, "vkrun: cannot read %s\n", path); exit(2); }
    fseek(f, 0, SEEK_END);
    *n = ftell(f);
    rewind(f);
    void *p = malloc(*n + 4);
    if (fread(p, 1, *n, f) != *n) exit(2);
    fclose(f);
    return p;
}

typedef struct {
    const char *path;
    size_t size;
    VkBuffer buffer;
    char *mapped;
    VkDeviceAddress address;
} Buffer;

static VkDevice device;
static VkPhysicalDevice gpu;

static Buffer make(const char *path, int addresses) {
    Buffer b = {path, 0, 0, 0, 0};
    void *bytes = readAll(path, &b.size);
    VkBufferCreateInfo bi = {VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};
    bi.size = b.size;
    bi.usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT | (addresses ? VK_BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT : 0);
    CHECK(vkCreateBuffer(device, &bi, 0, &b.buffer));
    VkMemoryRequirements need;
    vkGetBufferMemoryRequirements(device, b.buffer, &need);
    VkPhysicalDeviceMemoryProperties mem;
    vkGetPhysicalDeviceMemoryProperties(gpu, &mem);
    uint32_t type = 0, want = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
    while (type < mem.memoryTypeCount && !(need.memoryTypeBits >> type & 1 && (mem.memoryTypes[type].propertyFlags & want) == want)) type++;
    VkMemoryAllocateFlagsInfo flags = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_FLAGS_INFO};
    flags.flags = VK_MEMORY_ALLOCATE_DEVICE_ADDRESS_BIT;
    VkMemoryAllocateInfo ai = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};
    ai.pNext = addresses ? &flags : 0;
    ai.allocationSize = need.size;
    ai.memoryTypeIndex = type;
    VkDeviceMemory memory;
    CHECK(vkAllocateMemory(device, &ai, 0, &memory));
    CHECK(vkBindBufferMemory(device, b.buffer, memory, 0));
    CHECK(vkMapMemory(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&b.mapped));
    memcpy(b.mapped, bytes, b.size);
    free(bytes);
    if (addresses) {
        VkBufferDeviceAddressInfo da = {VK_STRUCTURE_TYPE_BUFFER_DEVICE_ADDRESS_INFO};
        da.buffer = b.buffer;
        b.address = vkGetBufferDeviceAddress(device, &da);
    }
    return b;
}

static int skip(const char *why) {
    printf("SKIP: %s\n", why);
    return 77;
}

int main(int argc, char **argv) {
    if (argc < 6) return fprintf(stderr, "usage: vkrun FILE.spv ENTRY GX GY GZ RES...\n"), 2;
    size_t bytes;
    uint32_t *code = readAll(argv[1], &bytes);

    // what the module needs: its capabilities, and which bindings are uniform buffers (storage class 2)
    int wants[4] = {0}; // addresses, Int64, Float16, subgroups
    uint32_t bindingOf[4096] = {0}, uniform[64] = {0};
    for (size_t i = 5; i < bytes/4; i += code[i] >> 16) {
        uint32_t op = code[i] & 0xffff;
        if (op == 17) {
            wants[0] |= code[i + 1] == 5347;
            wants[1] |= code[i + 1] == 11;
            wants[2] |= code[i + 1] == 9;
            wants[3] |= code[i + 1] >= 61 && code[i + 1] <= 68;
        }
        if (op == 71 && code[i + 2] == 33 && code[i + 1] < 4096) bindingOf[code[i + 1]] = code[i + 3];
        if (op == 59 && code[i + 3] == 2 && code[i + 2] < 4096 && bindingOf[code[i + 2]] < 64) uniform[bindingOf[code[i + 2]]] = 1;
    }

    VkApplicationInfo app = {VK_STRUCTURE_TYPE_APPLICATION_INFO};
    app.apiVersion = VK_API_VERSION_1_2;
    VkInstanceCreateInfo ii = {VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO};
    ii.pApplicationInfo = &app;
    VkInstance instance;
    if (vkCreateInstance(&ii, 0, &instance)) return skip("no Vulkan 1.2");
    uint32_t one = 1;
    vkEnumeratePhysicalDevices(instance, &one, &gpu);
    if (!one) return skip("no Vulkan device");
    VkPhysicalDeviceVulkan12Features have12 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES}, use12 = have12;
    VkPhysicalDeviceFeatures2 have = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, &have12}, use = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, &use12};
    vkGetPhysicalDeviceFeatures2(gpu, &have);
    if (wants[0] && !have12.bufferDeviceAddress) return skip("the device has no buffer addresses");
    if (wants[1] && !have.features.shaderInt64) return skip("the device has no 64-bit integers");
    if (wants[2] && !have12.shaderFloat16) return skip("the device has no f16");
    use12.bufferDeviceAddress = wants[0];
    use.features.shaderInt64 = wants[1];
    use12.shaderFloat16 = wants[2];
    uint32_t families = 16, family = 0;
    VkQueueFamilyProperties fp[16];
    vkGetPhysicalDeviceQueueFamilyProperties(gpu, &families, fp);
    while (family < families && !(fp[family].queueFlags & VK_QUEUE_COMPUTE_BIT)) family++;
    if (family == families) return skip("no compute queue");
    float priority = 1;
    VkDeviceQueueCreateInfo qi = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO};
    qi.queueFamilyIndex = family;
    qi.queueCount = 1;
    qi.pQueuePriorities = &priority;
    VkDeviceCreateInfo di = {VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, &use};
    di.queueCreateInfoCount = 1;
    di.pQueueCreateInfos = &qi;
    CHECK(vkCreateDevice(gpu, &di, 0, &device));

    Buffer bufs[64], data[64];
    uint32_t nbufs = 0, ndata = 0;
    for (int a = 6; a < argc; a++) {
        unsigned b, at, d;
        if (nbufs == 64 || ndata == 64) return 2;
        if (!strncmp(argv[a], "buf:", 4)) bufs[nbufs++] = make(argv[a] + 4, 0);
        else if (!strncmp(argv[a], "data:", 5)) data[ndata++] = make(argv[a] + 5, 1);
        else if (sscanf(argv[a], "addr:%u:%u:%u", &b, &at, &d) == 3 && b < nbufs && d < ndata && at + 8 <= bufs[b].size) memcpy(bufs[b].mapped + at, &data[d].address, 8);
        else return printf("SKIP: vkrun has no %s\n", argv[a]), 77;
    }

    VkDescriptorSetLayoutBinding lb[64];
    memset(lb, 0, sizeof lb);
    for (uint32_t i = 0; i < nbufs; i++) {
        lb[i].binding = i;
        lb[i].descriptorType = uniform[i] ? VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER : VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
        lb[i].descriptorCount = 1;
        lb[i].stageFlags = VK_SHADER_STAGE_COMPUTE_BIT;
    }
    VkDescriptorSetLayoutCreateInfo li = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO};
    li.bindingCount = nbufs;
    li.pBindings = lb;
    VkDescriptorSetLayout setLayout;
    CHECK(vkCreateDescriptorSetLayout(device, &li, 0, &setLayout));
    VkPipelineLayoutCreateInfo pli = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO};
    pli.setLayoutCount = 1;
    pli.pSetLayouts = &setLayout;
    VkPipelineLayout layout;
    CHECK(vkCreatePipelineLayout(device, &pli, 0, &layout));
    VkShaderModuleCreateInfo mi = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO};
    mi.codeSize = bytes;
    mi.pCode = code;
    VkComputePipelineCreateInfo ci = {VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO};
    ci.layout = layout;
    ci.stage.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
    ci.stage.stage = VK_SHADER_STAGE_COMPUTE_BIT;
    ci.stage.pName = argv[2];
    CHECK(vkCreateShaderModule(device, &mi, 0, &ci.stage.module));
    VkPipeline pipeline;
    CHECK(vkCreateComputePipelines(device, 0, 1, &ci, 0, &pipeline));

    VkDescriptorPoolSize sizes[2] = {{VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, 64}, {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 64}};
    VkDescriptorPoolCreateInfo pi = {VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO};
    pi.maxSets = 1;
    pi.poolSizeCount = 2;
    pi.pPoolSizes = sizes;
    VkDescriptorPool pool;
    CHECK(vkCreateDescriptorPool(device, &pi, 0, &pool));
    VkDescriptorSetAllocateInfo si = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO};
    si.descriptorPool = pool;
    si.descriptorSetCount = 1;
    si.pSetLayouts = &setLayout;
    VkDescriptorSet set;
    CHECK(vkAllocateDescriptorSets(device, &si, &set));
    for (uint32_t i = 0; i < nbufs; i++) {
        VkDescriptorBufferInfo info = {bufs[i].buffer, 0, VK_WHOLE_SIZE};
        VkWriteDescriptorSet w = {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET};
        w.dstSet = set;
        w.dstBinding = i;
        w.descriptorCount = 1;
        w.descriptorType = lb[i].descriptorType;
        w.pBufferInfo = &info;
        vkUpdateDescriptorSets(device, 1, &w, 0, 0);
    }

    VkCommandPoolCreateInfo cpi = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
    cpi.queueFamilyIndex = family;
    VkCommandPool commands;
    CHECK(vkCreateCommandPool(device, &cpi, 0, &commands));
    VkCommandBufferAllocateInfo cai = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO};
    cai.commandPool = commands;
    cai.commandBufferCount = 1;
    VkCommandBuffer cb;
    CHECK(vkAllocateCommandBuffers(device, &cai, &cb));
    VkCommandBufferBeginInfo begin = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
    CHECK(vkBeginCommandBuffer(cb, &begin));
    vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
    vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, 0);
    vkCmdDispatch(cb, atoi(argv[3]), atoi(argv[4]), atoi(argv[5]));
    CHECK(vkEndCommandBuffer(cb));
    VkSubmitInfo submit = {VK_STRUCTURE_TYPE_SUBMIT_INFO};
    submit.commandBufferCount = 1;
    submit.pCommandBuffers = &cb;
    VkQueue queue;
    vkGetDeviceQueue(device, family, 0, &queue);
    CHECK(vkQueueSubmit(queue, 1, &submit, 0));
    CHECK(vkQueueWaitIdle(queue));
    for (uint32_t i = 0; i < nbufs; i++) {
        char path[4096];
        snprintf(path, sizeof path, "%s.out", bufs[i].path);
        FILE *f = fopen(path, "wb");
        if (!f || fwrite(bufs[i].mapped, 1, bufs[i].size, f) != bufs[i].size || fclose(f)) return 2;
    }
    return 0;
}
