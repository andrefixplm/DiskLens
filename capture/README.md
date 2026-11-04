# What we found in C:\PORTABLES\TreeSizeFreePortable\App\TreeSizeFree\TreeSizeFree.exe

TreeSizeFree.exe is a program for Windows, built for x86_64 (64-bit). It looks like it was made with Delphi or C++Builder. Its internal names were removed (stripped), so most functions will have generated names.

Evidence ev_c73806e53493b239c546c4b29b3e77176fb70e7d4bab57ea470c44613aa18c81.

```json
{
  "architecture": "x86_64",
  "bits": 64,
  "dotnet_arch": null,
  "entry_point": "0x2bc03d0",
  "format": "pe",
  "format_name": "PE (Windows)",
  "kind": "executable",
  "libraries": [
    "IMAGEHLP.DLL",
    "SHFolder.dll",
    "URLMON.DLL",
    "VirtDisk.dll",
    "WTSAPI32.DLL",
    "advapi32.dll",
    "api-ms-win-crt-stdio-l1-1-0.dll",
    "api-ms-win-crt-string-l1-1-0.dll",
    "bcrypt.dll",
    "comctl32.dll",
    "comdlg32.dll",
    "crypt32.dll",
    "gdi32.dll",
    "kernel32.dll",
    "mpr.dll",
    "msvcrt.dll",
    "netapi32.dll",
    "ntdll.dll",
    "ole32.dll",
    "oleacc.dll",
    "oleaut32.dll",
    "shell32.dll",
    "shlwapi.dll",
    "user32.dll",
    "usp10.dll",
    "version.dll",
    "winhttp.dll",
    "wininet.dll",
    "winmm.dll",
    "winspool.drv",
    "wintrust.dll",
    "wsock32.dll"
  ],
  "next_steps": [
    {
      "tool": "core_overview_show",
      "why": "a one-page summary: sections, imports, counts"
    },
    {
      "tool": "native_functions_list",
      "why": "every function we found"
    },
    {
      "tool": "native_strings_find",
      "why": "find text the program shows or uses"
    },
    {
      "tool": "native_function_study",
      "why": "a full dossier on one function (start with main or the entry point)"
    },
    {
      "tool": "core_feature_find",
      "why": "follow a word you see in the app to the code behind it"
    },
    {
      "tool": "native_pe_resources_list",
      "why": "icons, version information and the manifest"
    }
  ],
  "operating_system": "Windows",
  "plain_english": "TreeSizeFree.exe is a program for Windows, built for x86_64 (64-bit). It looks like it was made with Delphi or C++Builder. Its internal names were removed (stripped), so most functions will have generated names.",
  "recommended_toolsets": [
    "core",
    "native",
    "formats"
  ],
  "stripped": true,
  "symbol_table_stripped": true,
  "toolchain_hints": [
    {
      "category": "language",
      "evidence": "Borland/Embarcadero markers",
      "id": "delphi",
      "label": "Delphi or C++Builder",
      "strength": "weak"
    }
  ]
}
```

## Ghidra

Deep mode: Ghidra has analysed C:\PORTABLES\TreeSizeFreePortable\App\TreeSizeFree\TreeSizeFree.exe (101 min), so decompiling it is quick.
