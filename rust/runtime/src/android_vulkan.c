// ggml-vulkan uses Vulkan-Hpp's dynamic dispatcher plus four direct loader
// references. Resolve those four locally so a missing or Vulkan 1.0 loader
// cannot prevent the entire SDK (including CPU inference) from loading.
// Keep symbols private to the SDK. No process-wide environment changes.
#include <dlfcn.h>
#include <stdlib.h>
#include <pthread.h>
#include <string.h>
#include <vulkan/vulkan.h>

static pthread_once_t once = PTHREAD_ONCE_INIT;
static PFN_vkGetInstanceProcAddr get_instance;
static PFN_vkGetDeviceProcAddr get_device;
static PFN_vkGetPhysicalDeviceFeatures2 get_features;
static PFN_vkCmdCopyBuffer copy_buffer;
static PFN_vkCreateDevice create_device;
static PFN_vkGetPhysicalDeviceProperties get_properties;

static void load_vulkan(void) {
    // The dispatcher retains these pointers for the lifetime of the process.
    void *lib = dlopen("libvulkan.so", RTLD_LOCAL | RTLD_NOW);
    if (!lib) return;
    get_instance = (PFN_vkGetInstanceProcAddr)dlsym(lib, "vkGetInstanceProcAddr");
    get_device = (PFN_vkGetDeviceProcAddr)dlsym(lib, "vkGetDeviceProcAddr");
    get_features = (PFN_vkGetPhysicalDeviceFeatures2)dlsym(lib, "vkGetPhysicalDeviceFeatures2");
    copy_buffer = (PFN_vkCmdCopyBuffer)dlsym(lib, "vkCmdCopyBuffer");
    create_device = (PFN_vkCreateDevice)dlsym(lib, "vkCreateDevice");
    get_properties = (PFN_vkGetPhysicalDeviceProperties)dlsym(lib, "vkGetPhysicalDeviceProperties");
    if (!get_device || !get_features || !copy_buffer) get_instance = NULL;
}

static VkResult VKAPI_CALL unsupported(uint32_t *version) {
    (void)version;
    return VK_ERROR_INCOMPATIBLE_DRIVER;
}

// Vulkan 1.1 promoted 16-bit storage to core. Some Android drivers expose
// the feature but omit the extension name that ggml always requests. Retry
// only when the driver rejects an extension. Preserve the feature request
// and every other extension so unsupported devices still fail normally.
static VkResult VKAPI_CALL create_compatible_device(VkPhysicalDevice physical,
        const VkDeviceCreateInfo *info, const VkAllocationCallbacks *allocator, VkDevice *device) {
    VkResult result = create_device(physical, info, allocator, device);
    if (result != VK_ERROR_EXTENSION_NOT_PRESENT) return result;
    VkPhysicalDeviceProperties properties;
    get_properties(physical, &properties);
    if (properties.apiVersion < VK_API_VERSION_1_1) return result;
    const char **names = calloc(info->enabledExtensionCount, sizeof(*names));
    if (!names) return result;
    VkDeviceCreateInfo retry = *info;
    retry.enabledExtensionCount = 0;
    retry.ppEnabledExtensionNames = names;
    for (uint32_t i = 0; i < info->enabledExtensionCount; ++i) {
        const char *name = info->ppEnabledExtensionNames[i];
        if (strcmp(name, VK_KHR_16BIT_STORAGE_EXTENSION_NAME) != 0) {
            names[retry.enabledExtensionCount++] = name;
        }
    }
    if (retry.enabledExtensionCount < info->enabledExtensionCount) {
        result = create_device(physical, &retry, allocator, device);
    }
    free(names);
    return result;
}

VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL vkGetInstanceProcAddr(VkInstance instance, const char *name) {
    pthread_once(&once, load_vulkan);
    PFN_vkVoidFunction proc = get_instance ? get_instance(instance, name) : NULL;
    // A Vulkan 1.0 loader has no vkEnumerateInstanceVersion. ggml calls it
    // unconditionally, but handles a failed version check at registration.
    if (!proc && strcmp(name, "vkEnumerateInstanceVersion") == 0) {
        return (PFN_vkVoidFunction)unsupported;
    }
    if (proc && create_device && get_properties && strcmp(name, "vkCreateDevice") == 0) {
        return (PFN_vkVoidFunction)create_compatible_device;
    }
    return proc;
}

VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL vkGetDeviceProcAddr(VkDevice device, const char *name) {
    pthread_once(&once, load_vulkan);
    return get_device ? get_device(device, name) : NULL;
}

VKAPI_ATTR void VKAPI_CALL vkGetPhysicalDeviceFeatures2(VkPhysicalDevice device,
                                                       VkPhysicalDeviceFeatures2 *features) {
    pthread_once(&once, load_vulkan);
    if (get_features) get_features(device, features);
}

VKAPI_ATTR void VKAPI_CALL vkCmdCopyBuffer(VkCommandBuffer command, VkBuffer src, VkBuffer dst,
                                           uint32_t count, const VkBufferCopy *regions) {
    pthread_once(&once, load_vulkan);
    if (copy_buffer) copy_buffer(command, src, dst, count, regions);
}
