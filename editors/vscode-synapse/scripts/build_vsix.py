#!/usr/bin/env python3
"""0-Dep OPC 표준 VS Code 확장(.vsix) 패키저 (editors/vscode-synapse/scripts/build_vsix.py)"""
import json
import os
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PKG = json.load(open(os.path.join(ROOT, "package.json"), "r", encoding="utf-8"))
OUT_NAME = f"{PKG['name']}-{PKG['version']}.vsix"
OUT_PATH = os.path.join(ROOT, OUT_NAME)

INCLUDE_FILES = [
    "package.json",
    "language-configuration.json",
    "dist/extension.js",
    "syntaxes/synapse.tmLanguage.json",
    "snippets/synapse.json",
    "README.md",
    "LICENSE.txt",
    "icon.png",
]

CONTENT_TYPES = """<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension=".json" ContentType="application/json"/>
  <Default Extension=".js" ContentType="application/javascript"/>
  <Default Extension=".md" ContentType="text/markdown"/>
  <Default Extension=".txt" ContentType="text/plain"/>
  <Default Extension=".png" ContentType="image/png"/>
  <Default Extension=".vsixmanifest" ContentType="text/xml"/>
</Types>
"""

MANIFEST = f"""<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="{PKG['name']}" Version="{PKG['version']}" Publisher="{PKG['publisher']}"/>
    <DisplayName>{PKG['displayName']}</DisplayName>
    <Description xml:space="preserve">{PKG['description']}</Description>
    <Tags>{",".join(PKG.get("keywords", []))}</Tags>
    <Categories>{",".join(PKG.get("categories", []))}</Categories>
    <License>extension/LICENSE.txt</License>
    <Icon>extension/icon.png</Icon>
  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code"/>
  </Installation>
  <Dependencies/>
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Content.License" Path="extension/LICENSE.txt" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Icons.Default" Path="extension/icon.png" Addressable="true"/>
  </Assets>
</PackageManifest>
"""

for rel in INCLUDE_FILES:
    full = os.path.join(ROOT, rel)
    if not os.path.exists(full):
        print(f"MISSING FILE: {full}", file=sys.stderr)
        sys.exit(1)

with zipfile.ZipFile(OUT_PATH, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    zf.writestr("[Content_Types].xml", CONTENT_TYPES)
    zf.writestr("extension.vsixmanifest", MANIFEST)
    for rel in INCLUDE_FILES:
        zf.write(os.path.join(ROOT, rel), f"extension/{rel}")

print(f"VSIX_OK path={OUT_PATH} size={os.path.getsize(OUT_PATH)} files={len(INCLUDE_FILES) + 2}")
