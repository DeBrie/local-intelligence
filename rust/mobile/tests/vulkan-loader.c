// Host-only test. No Vulkan loader, driver or Android device required.
#include <assert.h>
#include "../../runtime/src/android_vulkan.c"

static uint32_t version;
static VkResult first_result;
static uint32_t calls;
static const VkPhysicalDevice16BitStorageFeatures feature = {
    .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_16BIT_STORAGE_FEATURES,
    .storageBuffer16BitAccess = VK_TRUE,
};

static void VKAPI_CALL properties(VkPhysicalDevice device, VkPhysicalDeviceProperties *out) {
    (void)device;
    out->apiVersion = version;
}

static VkResult VKAPI_CALL create(VkPhysicalDevice physical, const VkDeviceCreateInfo *info,
                                   const VkAllocationCallbacks *allocator, VkDevice *device) {
    (void)physical;
    (void)allocator;
    (void)device;
    assert(info->pNext == &feature && feature.storageBuffer16BitAccess);
    if (++calls == 1) return first_result;
    assert(info->enabledExtensionCount == 1);
    assert(strcmp(info->ppEnabledExtensionNames[0], VK_KHR_SHADER_FLOAT16_INT8_EXTENSION_NAME) == 0);
    return VK_SUCCESS;
}

static PFN_vkVoidFunction VKAPI_CALL lookup(VkInstance instance, const char *name) {
    (void)instance;
    if (strcmp(name, "vkCreateDevice") == 0) return (PFN_vkVoidFunction)create;
    return NULL;
}

static void no_loader(void) {}

int main(void) {
    // Simulate absent libvulkan and an old loader missing the version function.
    pthread_once(&once, no_loader);
    for (int i = 0; i < 2; ++i) {
        get_instance = i ? lookup : NULL;
        PFN_vkEnumerateInstanceVersion enumerate = (PFN_vkEnumerateInstanceVersion)
            vkGetInstanceProcAddr(NULL, "vkEnumerateInstanceVersion");
        uint32_t api = 0;
        assert(enumerate && enumerate(&api) == VK_ERROR_INCOMPATIBLE_DRIVER);
        assert(!vkGetInstanceProcAddr(NULL, "unknown"));
    }
    create_device = create;
    get_properties = properties;
    PFN_vkCreateDevice request = (PFN_vkCreateDevice)vkGetInstanceProcAddr(NULL, "vkCreateDevice");
    const char *names[] = {VK_KHR_16BIT_STORAGE_EXTENSION_NAME, VK_KHR_SHADER_FLOAT16_INT8_EXTENSION_NAME};
    VkDeviceCreateInfo info = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
        .pNext = &feature,
        .enabledExtensionCount = 2,
        .ppEnabledExtensionNames = names,
    };
    version = VK_API_VERSION_1_2;
    first_result = VK_ERROR_EXTENSION_NOT_PRESENT;
    assert(request(NULL, &info, NULL, NULL) == VK_SUCCESS && calls == 2);
    assert(info.enabledExtensionCount == 2 && info.ppEnabledExtensionNames == names);

    // Never retry on an old driver, a missing feature or a working driver.
    calls = 0;
    version = VK_API_VERSION_1_0;
    assert(request(NULL, &info, NULL, NULL) == VK_ERROR_EXTENSION_NOT_PRESENT && calls == 1);
    calls = 0;
    version = VK_API_VERSION_1_2;
    first_result = VK_ERROR_FEATURE_NOT_PRESENT;
    assert(request(NULL, &info, NULL, NULL) == VK_ERROR_FEATURE_NOT_PRESENT && calls == 1);
    calls = 0;
    first_result = VK_SUCCESS;
    assert(request(NULL, &info, NULL, NULL) == VK_SUCCESS && calls == 1);

    // An unrelated missing extension must still fail.
    calls = 0;
    first_result = VK_ERROR_EXTENSION_NOT_PRESENT;
    info.enabledExtensionCount = 1;
    info.ppEnabledExtensionNames = names + 1;
    assert(request(NULL, &info, NULL, NULL) == VK_ERROR_EXTENSION_NOT_PRESENT && calls == 1);
}
