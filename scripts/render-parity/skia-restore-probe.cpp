// Standalone CPU diagnostic. Link the same translation unit against each
// verified Skia archive. Never compiled into OpenPencil.
#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <vector>

#include "include/core/SkCanvas.h"
#include "include/core/SkColorSpace.h"
#include "include/core/SkData.h"
#include "include/core/SkImage.h"
#include "include/core/SkMatrix.h"
#include "include/core/SkPaint.h"
#include "include/core/SkPixmap.h"
#include "include/core/SkRRect.h"
#include "include/core/SkSamplingOptions.h"
#include "include/core/SkSurface.h"

static_assert(std::endian::native == std::endian::little);

using File = std::unique_ptr<FILE, decltype(&std::fclose)>;

[[noreturn]] static void fail(const char* path, const char* reason) {
    std::fprintf(stderr, "%s: %s\n", path, reason);
    std::exit(2);
}

template <typename T>
static void read(FILE* file, T* dest, size_t count, const char* path) {
    if (std::fread(dest, sizeof(T), count, file) != count) {
        fail(path, "short fixture");
    }
}

static size_t size_for(int32_t w, int32_t h, const char* path) {
    if (w <= 0 || h <= 0 || w > 2048 || h > 2048) {
        fail(path, "unexpected raster dimensions");
    }
    return size_t(w) * size_t(h) * 4;
}

static SkMatrix matrix(const std::array<float, 9>& m) {
    return SkMatrix::MakeAll(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8]);
}

static void restore(const char* input, const char* output) {
    File file(std::fopen(input, "rb"), std::fclose);
    if (!file) fail(input, "cannot open");
    std::array<char, 4> magic;
    std::array<int32_t, 8> header;
    std::array<float, 9> parent_ctm, device_ctm;
    std::array<float, 5> clip;
    read(file.get(), magic.data(), magic.size(), input);
    read(file.get(), header.data(), header.size(), input);
    read(file.get(), parent_ctm.data(), parent_ctm.size(), input);
    read(file.get(), device_ctm.data(), device_ctm.size(), input);
    read(file.get(), clip.data(), clip.size(), input);
    auto [w, h, src_w, src_h, x, y, mode, blend] = header;
    if (magic != std::array{'R', '4', '7', '1'} || mode < 0 || mode > 2 || blend < 0 || blend > 1) {
        fail(input, "unknown fixture protocol");
    }
    std::vector<uint8_t> dst(size_for(w, h, input)), src(size_for(src_w, src_h, input));
    read(file.get(), dst.data(), dst.size(), input);
    read(file.get(), src.data(), src.size(), input);
    if (std::fgetc(file.get()) != EOF) fail(input, "trailing fixture bytes");

    auto info = [](int32_t width, int32_t height) {
        return SkImageInfo::Make(width, height, kRGBA_8888_SkColorType, kPremul_SkAlphaType,
                                 SkColorSpace::MakeSRGB());
    };
    const auto initial_dst = dst;
    auto surface = SkSurfaces::WrapPixels(info(w, h), dst.data(), size_t(w) * 4);
    const auto src_info = info(src_w, src_h);
    auto image = SkImages::RasterFromData(src_info, SkData::MakeWithCopy(src.data(), src.size()),
                                          size_t(src_w) * 4);
    SkPixmap check;
    std::vector<uint8_t> readback(src.size());
    if (!surface || !image || !surface->peekPixels(&check) ||
        check.addr() != dst.data() || check.rowBytes() != size_t(w) * 4 || dst != initial_dst ||
        !image->readPixels(nullptr, src_info, readback.data(), size_t(src_w) * 4, 0, 0,
                           SkImage::kDisallow_CachingHint) || readback != src) {
        fail(input, "raster allocation or initial pixels");
    }

    auto* canvas = surface->getCanvas();
    canvas->concat(matrix(parent_ctm));
    if (mode) {
        auto [left, top, right, bottom, radius] = clip;
        canvas->clipRRect(SkRRect::MakeRectXY(SkRect::MakeLTRB(left, top, right, bottom),
                                              radius, radius),
                          SkClipOp::kIntersect, mode == 1);
    }
    canvas->setMatrix(matrix(device_ctm));
    SkPaint paint;
    paint.setAlphaf(1.0f);
    paint.setBlendMode(blend ? SkBlendMode::kDstIn : SkBlendMode::kSrcOver);
    canvas->drawImage(image, x, y, SkSamplingOptions(), &paint);

    File sink(std::fopen(output, "wb"), std::fclose);
    if (!sink || std::fwrite(dst.data(), 1, dst.size(), sink.get()) != dst.size() ||
        std::fflush(sink.get()) != 0) {
        fail(output, "cannot write raster");
    }
}

int main(int argc, char** argv) {
    if (argc < 3 || argc % 2 != 1) {
        fail(argv[0], "provide pairs of input .bin and output .rgba paths");
    }
    for (int i = 1; i < argc; i += 2) restore(argv[i], argv[i + 1]);
}
