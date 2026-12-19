// A slice of the AIVERSE RHI (engine/gfx/Gfx.h): an interface with defaults, two backends, a caller.
#include <cstdio>
#include <map>
#include <memory>
#include <string>
#include <vector>

struct Buffer {
    int id;
    int size;
};

class Device {
public:
    virtual ~Device() = default;
    virtual std::string name() const = 0;
    virtual Buffer createBuffer(int size) = 0;
    virtual void destroyBuffer(Buffer b) = 0;
    virtual int maxTextureSlots() const { return 16; }
    virtual bool supportsTextureViews() const { return false; }
    virtual int liveBytes() const = 0;
};

class CpuDevice : public Device {
    int next_ = 0;
    std::map<int, int> live_;
public:
    std::string name() const override { return "cpu"; }
    Buffer createBuffer(int size) override {
        next_++;
        live_[next_] = size;
        return Buffer{next_, size};
    }
    void destroyBuffer(Buffer b) override { live_.erase(b.id); }
    bool supportsTextureViews() const override { return true; }
    int liveBytes() const override {
        int s = 0;
        for (auto &kv : live_) s += kv.second;
        return s;
    }
};

class NullDevice : public Device {
    int made_ = 0;
public:
    std::string name() const override { return "null"; }
    Buffer createBuffer(int) override {
        made_++;
        return Buffer{0, 0};
    }
    void destroyBuffer(Buffer) override {}
    int maxTextureSlots() const override { return 0; }
    int liveBytes() const override { return 0; }
};

int upload(Device &dev, const std::vector<int> &sizes) {
    std::vector<Buffer> made;
    for (int s : sizes) made.push_back(dev.createBuffer(s));
    int bytes = dev.liveBytes();
    dev.destroyBuffer(made[0]);
    return bytes;
}

int main() {
    std::vector<std::unique_ptr<Device>> devs;
    devs.push_back(std::make_unique<CpuDevice>());
    devs.push_back(std::make_unique<NullDevice>());
    for (auto &d : devs) {
        int up = upload(*d, {16, 32, 64});
        printf("%s: %d bytes, %d left, %d slots, views %s\n", d->name().c_str(), up, d->liveBytes(), d->maxTextureSlots(),
               d->supportsTextureViews() ? "true" : "false");
    }
}
