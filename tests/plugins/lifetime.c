// Check the loader's reference counts and thread ownership below the
// language boundary. Fledge itself disallows sending ptr to another task.
#define _GNU_SOURCE
#include "adapter.c"
#include <assert.h>

#ifdef _WIN32
static int resident(const char *path) {
    (void)path;
    return GetModuleHandleA("one.dll") != NULL;
}
static DWORD WINAPI other_thread(void *id)
#else
#include <pthread.h>
static int resident(const char *path) {
    void *lib = dlopen(path, RTLD_NOW | RTLD_NOLOAD);
    if (!lib) return 0;
    dlclose(lib);
    return 1;
}
static void *other_thread(void *id)
#endif
{
    int32_t result;
    assert(fdgp_adapter_call_count(id, &result, 1) == FDGP_CLOSED);
    assert(fdgp_adapter_close(id) == FDGP_CLOSED);
    return 0;
}

int main(int argc, char **argv) {
    assert(argc == 2);
    const char *path = argv[1];
    void *a, *b;
    assert(!resident(path));
    assert(!fdgp_adapter_open(path, strlen(path), &a, 1));
    assert(!fdgp_adapter_open(path, strlen(path), &b, 1));
    assert(a != b && resident(path));
    assert(!fdgp_adapter_close(a));
    assert(resident(path));
#ifdef _WIN32
    HANDLE thread = CreateThread(NULL, 0, other_thread, b, 0, NULL);
    assert(thread);
    assert(WaitForSingleObject(thread, INFINITE) == WAIT_OBJECT_0);
    CloseHandle(thread);
#else
    pthread_t thread;
    assert(!pthread_create(&thread, NULL, other_thread, b));
    assert(!pthread_join(thread, NULL));
#endif
    int32_t result = -1;
    assert(!fdgp_adapter_call_count(b, &result, 1) && result == 0);
    assert(!fdgp_adapter_close(b));
    assert(!resident(path));
    assert(fdgp_adapter_call_count(b, &result, 1) == FDGP_CLOSED);
    return 0;
}
