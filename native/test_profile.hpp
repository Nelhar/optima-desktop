#pragma once
#include <windows.h>
#include "islands.hpp"

namespace optima {

// Only the explicitly enabled test host includes this header. Its build directory
// is private to the harness; the lease coordinates adapters, not external editors.
// Calls on a single instance are made serially by the host.
class TestProfile {
    static constexpr DWORD pathCap = 1024;
    struct Path {
        wchar_t text[pathCap]{};
        DWORD size{};

        bool append(const wchar_t* src, DWORD count) {
            if (count >= pathCap - size) return false;
            for (DWORD i = 0; i < count; ++i) text[size++] = src[i];
            text[size] = L'\0';
            return true;
        }
        bool append(const wchar_t* src) {
            DWORD count = 0;
            while (src[count]) ++count;
            return append(src, count);
        }
    };

    struct Handle {
        HANDLE value = INVALID_HANDLE_VALUE;
        Handle() = default;
        explicit Handle(HANDLE h) : value(h) {}
        Handle(const Handle&) = delete;
        Handle& operator=(const Handle&) = delete;
        ~Handle() { close(); }
        explicit operator bool() const { return value && value != INVALID_HANDLE_VALUE; }
        void close() {
            if (*this) CloseHandle(value);
            value = INVALID_HANDLE_VALUE;
        }
        void take(Handle& from) {
            close();
            value = from.value;
            from.value = INVALID_HANDLE_VALUE;
        }
    };

    struct Temp {
        Handle file;
        bool renamed{};
        explicit Temp(const Path& path) : file(CreateFileW(path.text, GENERIC_WRITE | FILE_READ_ATTRIBUTES | DELETE,
            FILE_SHARE_READ | FILE_SHARE_DELETE, nullptr, CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT, nullptr)) {}
        ~Temp() {
            // Never delete by name: a collision is not ours, and names can change.
            if (file && !renamed) {
                FILE_DISPOSITION_INFO info{TRUE};
                SetFileInformationByHandle(file.value, FileDispositionInfo, &info, sizeof(info));
            }
        }
    };

    static constexpr DWORD dirCap = pathCap / 2;
    static constexpr DWORD recordSize = 16;
    Handle lease_; // Destroy last, after releasing the pinned directory chain.
    Handle dirs_[dirCap];
    Handle image_;
    DWORD dirCount_{};
    Path dosDir_, device_, profile_, temporary_;

    static bool starts(const wchar_t* a, const wchar_t* prefix) {
        while (*prefix) if (*a++ != *prefix++) return false;
        return true;
    }
    static bool same(const wchar_t* a, const wchar_t* b) {
        while (*a && *a == *b) { ++a; ++b; }
        return *a == *b;
    }
    static bool decimal(wchar_t c) { return c >= L'0' && c <= L'9'; }
    static bool hex(wchar_t c) {
        return decimal(c) || (c >= L'a' && c <= L'f') || (c >= L'A' && c <= L'F');
    }
    static bool dosPath(Path& path, const wchar_t* raw) {
        if (starts(raw, L"\\\\?\\")) raw += 4;
        if ((raw[0] != L'F' && raw[0] != L'f') || raw[1] != L':' || raw[2] != L'\\') return false;
        if (!path.append(raw)) return false;
        path.text[0] = L'F';
        return true;
    }
    static bool cwdIs(const Path& expected) {
        wchar_t raw[pathCap]{};
        const DWORD size = GetCurrentDirectoryW(pathCap, raw);
        Path cwd;
        if (!size || size >= pathCap || !dosPath(cwd, raw)) return false;
        if (cwd.size > 3 && cwd.text[cwd.size - 1] == L'\\') cwd.text[--cwd.size] = L'\0';
        return same(cwd.text, expected.text);
    }
    static bool driveDevice(Path& out) {
        wchar_t raw[pathCap]{};
        if (!QueryDosDeviceW(L"F:", raw, pathCap)) return false;
        constexpr wchar_t prefix[] = L"\\Device\\HarddiskVolume";
        if (!starts(raw, prefix)) return false;
        const wchar_t* n = raw + (sizeof(prefix) / sizeof(*prefix) - 1);
        if (!decimal(*n)) return false;
        while (decimal(*n)) ++n;
        return !*n && GetDriveTypeW(L"F:\\") == DRIVE_FIXED && out.append(raw);
    }
    static bool component(const wchar_t* p, DWORD size) {
        if (!size || p[size - 1] == L'.' || p[size - 1] == L' ') return false;
        for (DWORD i = 0; i < size; ++i) {
            const wchar_t c = p[i];
            if (c < 32 || c == L'/' || c == L':' || c == L'?' || c == L'*' ||
                c == L'"' || c == L'<' || c == L'>' || c == L'|') return false;
        }
        return true;
    }
    static bool buildPaths(Path& directory, Path& image) {
        wchar_t raw[pathCap]{};
        const DWORD len = GetModuleFileNameW(nullptr, raw, pathCap);
        if (!len || len >= pathCap || !dosPath(image, raw)) return false;
        DWORD first = 3;
        for (DWORD i = first; i < image.size; ++i) {
            if (image.text[i] != L'\\') continue;
            if (!component(image.text + first, i - first)) return false;
            first = i + 1;
        }
        if (first == 3 || !component(image.text + first, image.size - first) ||
            !directory.append(image.text, first - 1)) return false;

        DWORD build = directory.size;
        while (build > 3 && directory.text[build - 1] != L'\\') --build;
        if (build == 3 || directory.size - build != 18 || !starts(directory.text + build, L"win32-")) return false;
        for (DWORD i = build + 6; i < directory.size; ++i) if (!hex(directory.text[i])) return false;
        DWORD parent = build - 1;
        while (parent > 3 && directory.text[parent - 1] != L'\\') --parent;
        return build - 1 - parent == 6 && starts(directory.text + parent, L"target\\");
    }

    static HANDLE directoryHandle(const wchar_t* path) {
        // Deny deletion/renaming while allowing ordinary create/rename of children.
        return CreateFileW(path, FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE,
            nullptr, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    }
    static bool plainDirectory(HANDLE h, BY_HANDLE_FILE_INFORMATION& info) {
        return GetFileInformationByHandle(h, &info) &&
            (info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) == FILE_ATTRIBUTE_DIRECTORY;
    }
    static bool finalName(HANDLE h, Path& out) {
        const DWORD n = GetFinalPathNameByHandleW(h, out.text, pathCap, FILE_NAME_NORMALIZED | VOLUME_NAME_GUID);
        if (!n || n >= pathCap) return false;
        out.size = n;
        return true;
    }
    static bool knownName(HANDLE h, const Path& expected) {
        Path actual;
        return finalName(h, actual) && same(actual.text, expected.text);
    }
    static bool plainFile(HANDLE h, const Path& expected) {
        BY_HANDLE_FILE_INFORMATION info{};
        return GetFileType(h) == FILE_TYPE_DISK && GetFileInformationByHandle(h, &info) &&
            !(info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) &&
            info.nNumberOfLinks == 1 && knownName(h, expected);
    }
    static HANDLE newLease(const BY_HANDLE_FILE_INFORMATION& info) {
        constexpr wchar_t hexDigits[] = L"0123456789abcdef";
        Path name;
        if (!name.append(L"Global\\Optima.TestProfile03.")) return nullptr;
        const DWORD id[]{info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow};
        for (DWORD word : id) {
            wchar_t part[8];
            for (DWORD i = 0; i < 8; ++i) part[i] = hexDigits[(word >> (28u - 4u * i)) & 15u];
            if (!name.append(part, 8)) return nullptr;
        }
        SetLastError(ERROR_SUCCESS);
        HANDLE event = CreateEventW(nullptr, TRUE, FALSE, name.text);
        if (event && GetLastError() == ERROR_ALREADY_EXISTS) {
            CloseHandle(event);
            return nullptr;
        }
        return event;
    }
    bool ready() const {
        Path current;
        if (!lease_ || !cwdIs(dosDir_) || !driveDevice(current) || !same(current.text, device_.text)) return false;
        BY_HANDLE_FILE_INFORMATION info{};
        for (DWORD i = 0; i < dirCount_; ++i) if (!plainDirectory(dirs_[i].value, info)) return false;
        return true;
    }
    HANDLE existingProfile() const {
        return CreateFileW(profile_.text, GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    }

    // OP03, version 1, two edge bytes, three bool bytes, two mode bytes,
    // then little-endian CRC-32/ISO-HDLC over the first 12 bytes.
    static constexpr unsigned char signature[]{'O', 'P', '0', '3', 1};
    static bool edge(int value) { return value >= 0 && value <= 3; }
    static bool mode(int value) { return value >= 0 && value <= 2; }
    static DWORD crc(const unsigned char* data) {
        DWORD value = 0xffffffffUL;
        for (DWORD i = 0; i < recordSize - 4; ++i) {
            value ^= data[i];
            for (int bit = 0; bit < 8; ++bit)
                value = (value >> 1) ^ ((value & 1u) ? 0xedb88320UL : 0u);
        }
        return value ^ 0xffffffffUL;
    }
    static bool decode(const unsigned char* data, Settings03& out) {
        for (DWORD i = 0; i < sizeof(signature); ++i) if (data[i] != signature[i]) return false;
        if (!edge(data[5]) || !edge(data[6]) || data[7] > 1 || data[8] > 1 || data[9] > 1 ||
            !mode(data[10]) || !mode(data[11])) return false;
        const DWORD sum = crc(data);
        for (DWORD i = 0; i < 4; ++i)
            if (data[12 + i] != static_cast<unsigned char>(sum >> (8u * i))) return false;
        out = {data[5], data[6], data[7] != 0, data[8] != 0, data[9] != 0,
            static_cast<GlyphMode>(data[10]), static_cast<GlyphMode>(data[11])};
        return true;
    }

public:
    enum class Fault { none, shortWrite, flush, replace };
    TestProfile() = default;
    TestProfile(const TestProfile&) = delete;
    TestProfile& operator=(const TestProfile&) = delete;

    bool open() {
        if (lease_) return ready();
        Path directory, exe, device;
        if (!buildPaths(directory, exe) || !cwdIs(directory) || !driveDevice(device)) return false;

        Handle chain[dirCap];
        chain[0].value = directoryHandle(L"\\\\?\\F:\\");
        BY_HANDLE_FILE_INFORMATION info{};
        Path physical;
        wchar_t fs[16]{};
        if (!chain[0] || !plainDirectory(chain[0].value, info) ||
            !GetVolumeInformationByHandleW(chain[0].value, nullptr, 0, nullptr, nullptr, nullptr, fs, 16) ||
            !same(fs, L"NTFS") || !finalName(chain[0].value, physical) ||
            !starts(physical.text, L"\\\\?\\Volume{")) return false;
        if (physical.text[physical.size - 1] != L'\\' && !physical.append(L"\\")) return false;

        // Walk from the volume root, opening only the next component, without following reparse points.
        DWORD count = 1;
        for (DWORD start = 3; start < directory.size; ) {
            DWORD end = start;
            while (end < directory.size && directory.text[end] != L'\\') ++end;
            if (count == dirCap || !physical.append(directory.text + start, end - start)) return false;
            auto& current = chain[count++];
            current.value = directoryHandle(physical.text);
            if (!current || !plainDirectory(current.value, info) || !knownName(current.value, physical)) return false;
            if (!physical.append(L"\\")) return false;
            start = end + 1;
        }
        // The builder passes its still-open, exclusively created per-run marker as stdin.
        // A directory name, flag or stale marker alone is not a build session.
        Path marker = physical;
        const auto proof = GetStdHandle(STD_INPUT_HANDLE);
        if (!marker.append(L"profile.session") || !proof || proof==INVALID_HANDLE_VALUE ||
            !plainFile(proof, marker)) return false;
        Path image = physical, profile = physical, temporary = physical, currentDevice;
        if (!image.append(exe.text + directory.size + 1) || !profile.append(L"islands.bin") ||
            !temporary.append(L"islands.bin.tmp")) return false;
        Handle openedImage(CreateFileW(image.text, GENERIC_READ, FILE_SHARE_READ, nullptr,
            OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, nullptr));
        if (!openedImage || !plainFile(openedImage.value, image)) return false;
        Handle lease(newLease(info));
        if (!lease || !cwdIs(directory) || !driveDevice(currentDevice) || !same(device.text, currentDevice.text)) return false;
        dosDir_ = directory;
        device_ = device;
        profile_ = profile;
        temporary_ = temporary;
        for (DWORD i = 0; i < count; ++i) dirs_[i].take(chain[i]);
        dirCount_ = count;
        image_.take(openedImage);
        lease_.take(lease);
        return true;
    }

    bool load(Settings03& out) {
        out = Settings03{};
        if (!ready()) return false;
        Handle file(existingProfile());
        if (!file) return GetLastError() == ERROR_FILE_NOT_FOUND;
        LARGE_INTEGER size{};
        unsigned char data[recordSize + 1]{};
        DWORD read{};
        return plainFile(file.value, profile_) && GetFileSizeEx(file.value, &size) &&
            size.QuadPart == recordSize && ReadFile(file.value, data, recordSize + 1, &read, nullptr) &&
            read == recordSize && decode(data, out);
    }

    bool commit(const Settings03& settings, Fault fault = Fault::none) {
        const int receipt = static_cast<int>(settings.receiptMode), book = static_cast<int>(settings.bookMode);
        if (!edge(settings.system) || !edge(settings.islands) || !mode(receipt) || !mode(book) ||
            (fault != Fault::none && fault != Fault::shortWrite && fault != Fault::flush && fault != Fault::replace) ||
            !ready()) return false;
        unsigned char data[recordSize]{};
        for (DWORD i = 0; i < sizeof(signature); ++i) data[i] = signature[i];
        data[5] = static_cast<unsigned char>(settings.system);
        data[6] = static_cast<unsigned char>(settings.islands);
        data[7] = settings.separate;
        data[8] = settings.captions;
        data[9] = settings.bookFirst;
        data[10] = static_cast<unsigned char>(receipt);
        data[11] = static_cast<unsigned char>(book);
        const DWORD sum = crc(data);
        for (DWORD i = 0; i < 4; ++i) data[12 + i] = static_cast<unsigned char>(sum >> (8u * i));

        Handle before(existingProfile());
        if (before) {
            // Hold the original against replacement while validating it, before creating any temporary.
            Settings03 prior;
            if (!plainFile(before.value, profile_) || !load(prior)) return false;
        } else if (GetLastError() != ERROR_FILE_NOT_FOUND) return false;
        Temp temp(temporary_);
        if (!temp.file || !plainFile(temp.file.value, temporary_)) return false;
        DWORD written{};
        const DWORD requested = fault == Fault::shortWrite ? recordSize - 1 : recordSize;
        if (!WriteFile(temp.file.value, data, requested, &written, nullptr) || written != recordSize ||
            fault == Fault::flush || !FlushFileBuffers(temp.file.value) || fault == Fault::replace) return false;

        if (!ready() || !plainFile(temp.file.value, temporary_) || (before && !plainFile(before.value, profile_)))
            return false;
        const DWORD flags = before ? MOVEFILE_REPLACE_EXISTING : 0;
        // MoveFileEx cannot replace an open destination. The lease stays held across this gap.
        before.close();
        if (!MoveFileExW(temporary_.text, profile_.text, flags)) return false;
        temp.renamed = true;
        return true;
    }
};

} // namespace optima
