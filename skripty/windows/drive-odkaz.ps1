# =============================================================================
#  Drive odkaz (Windows)
#  Vezme odkaz na Google Drive ze schránky (nebo z parametru) a ukáže soubor
#  v Průzkumníku – na disku, který vytváří aplikace Google Drive for desktop.
#
#  Odkaz se převádí na cestu přes lokální databázi Drive for desktop
#  (%LOCALAPPDATA%\Google\DriveFS\<účet>\metadata_sqlite_db), takže to funguje
#  offline a bez přihlašování. SQLite se čte přes winsqlite3.dll, která je
#  součástí Windows 10/11 – nic dalšího se instalovat nemusí.
#
#  Použití:
#     drive-odkaz.ps1                     # vezme odkaz ze schránky
#     drive-odkaz.ps1 -Link "<odkaz>"     # odkaz jako parametr
#     drive-odkaz.ps1 -Diag -Link "<odkaz>"   # vypíše, co se děje (ladění)
#
#  Proměnné prostředí (nepovinné):
#     DRIVE_ODKAZ_ROOTS   kořeny disku oddělené středníkem (např. G:\), když je
#                         skript nenajde sám
# =============================================================================
param(
    [string]$Link = "",
    [switch]$Diag,
    [switch]$Warmup
)

$ErrorActionPreference = 'Stop'
$AppName = 'Drive odkaz'
$DataDir = Join-Path $env:LOCALAPPDATA 'DriveOdkaz'

function Write-Dbg([string]$msg) { if ($Diag) { Write-Host "[debug] $msg" } }

function Show-Note([string]$msg) {
    if ($Diag) { Write-Host "OZNAMENI: $msg" }
    try {
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $n = New-Object System.Windows.Forms.NotifyIcon
        $n.Icon = [System.Drawing.SystemIcons]::Information
        $n.Visible = $true
        $n.ShowBalloonTip(5000, $AppName, $msg, [System.Windows.Forms.ToolTipIcon]::Info)
        Start-Sleep -Seconds 6
        $n.Dispose()
    } catch {
        try { [void][System.Windows.Forms.MessageBox]::Show($msg, $AppName) } catch { Write-Host $msg }
    }
}

# ------------------------------------------------------------ SQLite (winsqlite3)
$sqliteSrc = @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class DriveOdkazSqlite {
    const string Lib = "winsqlite3.dll";
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern int sqlite3_open_v2(byte[] filename, out IntPtr db, int flags, IntPtr vfs);
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern int sqlite3_close_v2(IntPtr db);
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern int sqlite3_busy_timeout(IntPtr db, int ms);
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern int sqlite3_prepare_v2(IntPtr db, byte[] sql, int nByte, out IntPtr stmt, IntPtr tail);
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern int sqlite3_step(IntPtr stmt);
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern int sqlite3_finalize(IntPtr stmt);
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern int sqlite3_column_count(IntPtr stmt);
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern IntPtr sqlite3_column_text(IntPtr stmt, int col);
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern int sqlite3_column_bytes(IntPtr stmt, int col);
    [DllImport(Lib, CallingConvention = CallingConvention.StdCall)]
    static extern IntPtr sqlite3_errmsg(IntPtr db);

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    static extern int SHParseDisplayName(string name, IntPtr ctx, out IntPtr pidl, uint sfgaoIn, out uint sfgaoOut);
    [DllImport("shell32.dll")]
    static extern int SHOpenFolderAndSelectItems(IntPtr pidlFolder, uint cidl, IntPtr[] apidl, uint flags);
    [DllImport("ole32.dll")]
    static extern void CoTaskMemFree(IntPtr pv);

    // Otevře okno Průzkumníku se zvýrazněnou položkou přímo přes běžící Průzkumník
    // (bez spouštění nového procesu explorer.exe).
    public static bool Reveal(string path) {
        IntPtr pidl; uint o;
        if (SHParseDisplayName(path, IntPtr.Zero, out pidl, 0, out o) != 0 || pidl == IntPtr.Zero) return false;
        try { return SHOpenFolderAndSelectItems(pidl, 0, null, 0) == 0; }
        finally { CoTaskMemFree(pidl); }
    }

    static byte[] U8(string s) { return Encoding.UTF8.GetBytes(s + "\0"); }

    // flags: 1 = jen pro čtení, 2|4 = čtení i zápis (pro dočasnou kopii)
    public static List<string[]> Query(string path, string sql, int flags) {
        IntPtr db;
        int rc = sqlite3_open_v2(U8(path), out db, flags, IntPtr.Zero);
        if (rc != 0) {
            if (db != IntPtr.Zero) sqlite3_close_v2(db);
            throw new Exception("sqlite open " + rc);
        }
        try {
            sqlite3_busy_timeout(db, 1500);
            IntPtr stmt;
            rc = sqlite3_prepare_v2(db, U8(sql), -1, out stmt, IntPtr.Zero);
            if (rc != 0) throw new Exception("sqlite prepare: " + Marshal.PtrToStringAnsi(sqlite3_errmsg(db)));
            List<string[]> rows = new List<string[]>();
            try {
                while ((rc = sqlite3_step(stmt)) == 100) {
                    int n = sqlite3_column_count(stmt);
                    string[] r = new string[n];
                    for (int i = 0; i < n; i++) {
                        IntPtr p = sqlite3_column_text(stmt, i);
                        int len = sqlite3_column_bytes(stmt, i);
                        if (p == IntPtr.Zero || len <= 0) { r[i] = ""; continue; }
                        byte[] b = new byte[len];
                        Marshal.Copy(p, b, 0, len);
                        r[i] = Encoding.UTF8.GetString(b);
                    }
                    rows.Add(r);
                }
                if (rc != 101) throw new Exception("sqlite step: " + Marshal.PtrToStringAnsi(sqlite3_errmsg(db)));
            } finally { sqlite3_finalize(stmt); }
            return rows;
        } finally { sqlite3_close_v2(db); }
    }
}
'@

function Initialize-Sqlite {
    if ('DriveOdkazSqlite' -as [type]) { return }
    $dll = Join-Path $DataDir 'DriveOdkazSqlite_v2.dll'
    if (Test-Path -LiteralPath $dll) {
        try { Add-Type -LiteralPath $dll } catch { }
    }
    if ('DriveOdkazSqlite' -as [type]) { return }
    # Zkompiluj jednou a ulož – další spuštění pak budou rychlejší.
    try {
        if (-not (Test-Path -LiteralPath $DataDir)) { New-Item -ItemType Directory -Path $DataDir | Out-Null }
        Add-Type -TypeDefinition $sqliteSrc -OutputAssembly $dll -OutputType Library -ErrorAction Stop
    } catch { }
    if ('DriveOdkazSqlite' -as [type]) { return }
    if (Test-Path -LiteralPath $dll) {
        try { Add-Type -LiteralPath $dll } catch { }
    }
    if ('DriveOdkazSqlite' -as [type]) { return }
    Add-Type -TypeDefinition $sqliteSrc
}

Initialize-Sqlite
if ($Warmup) { Write-Host 'OK'; exit 0 }

$script:TempDir = $null
function Invoke-Sql([string]$db, [string]$sql) {
    try {
        return ,([DriveOdkazSqlite]::Query($db, $sql, 1))
    } catch {
        Write-Dbg "čtení napřímo selhalo ($($_.Exception.Message)), zkouším kopii"
    }
    # Databáze je zamčená → přečti dočasnou kopii.
    if (-not $script:TempDir) {
        $script:TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ('drive-odkaz-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $script:TempDir | Out-Null
    }
    $acct = Split-Path -Leaf (Split-Path -Parent $db)
    $copy = Join-Path $script:TempDir "db_$acct"
    if (-not (Test-Path -LiteralPath $copy)) {
        Copy-Item -LiteralPath $db -Destination $copy
        if (Test-Path -LiteralPath "$db-wal") { Copy-Item -LiteralPath "$db-wal" -Destination "$copy-wal" }
    }
    return ,([DriveOdkazSqlite]::Query($copy, $sql, 6))
}

function Open-Folder([string]$path) {
    try { (New-Object -ComObject Shell.Application).Open($path); return } catch { }
    Start-Process -FilePath 'explorer.exe' -ArgumentList ('"' + $path + '"')
}

function Get-ChainSql([string]$cond) {
    return @"
WITH RECURSIVE
  target(sid) AS (SELECT stable_id FROM items WHERE $cond LIMIT 1),
  chain(sid, depth) AS (
    SELECT sid, 0 FROM target
    UNION ALL
    SELECT (SELECT parent_stable_id FROM stable_parents
             WHERE item_stable_id = c.sid ORDER BY parent_stable_id LIMIT 1), c.depth + 1
    FROM chain c
    WHERE c.depth < 64 AND EXISTS (SELECT 1 FROM stable_parents WHERE item_stable_id = c.sid)
  )
SELECT c.depth, i.stable_id, IFNULL(i.is_folder,0), IFNULL(i.mime_type,''), IFNULL(i.trashed,0),
       IFNULL(i.local_title,'')
FROM chain c JOIN items i ON i.stable_id = c.sid
ORDER BY c.depth DESC;
"@
}

function Get-Chain([string]$db, [string]$cond) {
    $rows = Invoke-Sql $db (Get-ChainSql $cond)
    $list = @()
    foreach ($r in $rows) {
        $list += [pscustomobject]@{
            StableId = $r[1]; IsFolder = ($r[2] -eq '1'); Mime = $r[3]
            Trashed = ($r[4] -eq '1'); Title = $r[5]
        }
    }
    return ,$list
}

try {
    # ------------------------------------------------------------ 1) odkaz → ID
    $fromClipboard = $false
    if (-not $Link) { $Link = (Get-Clipboard -Raw); $fromClipboard = $true }
    if (-not $Link) { $Link = '' }
    $Link = ($Link -replace '\s', '')
    # Odkazy z přesměrování (google.com/url?q=…) bývají zakódované – rozbalíme je.
    for ($i = 0; $i -lt 3 -and $Link -match '%[0-9A-Fa-f]{2}'; $i++) {
        $Link = [System.Uri]::UnescapeDataString($Link)
    }

    $fileId = $null
    $m = [regex]::Match($Link, '(/d/|/folders/|[?&]id=)([A-Za-z0-9_-]{10,})')
    if ($m.Success) { $fileId = $m.Groups[2].Value }
    elseif ($Link -match '^[A-Za-z0-9_-]{20,}$') { $fileId = $Link }

    if (-not $fileId) {
        if ($fromClipboard) { Show-Note 'Ve schránce není odkaz na Google Drive.' }
        else { Show-Note 'Tohle není odkaz na soubor nebo složku v Google Drive.' }
        exit 1
    }
    Write-Dbg "ID: $fileId"

    # --------------------------------------------------- 2) databáze účtů
    $dfs = Join-Path $env:LOCALAPPDATA 'Google\DriveFS'
    $dbs = @()
    if (Test-Path -LiteralPath $dfs) {
        $dbs = @(Get-ChildItem -LiteralPath $dfs -Directory |
                 Where-Object { $_.Name -match '^\d+$' } |
                 ForEach-Object { Join-Path $_.FullName 'metadata_sqlite_db' } |
                 Where-Object { Test-Path -LiteralPath $_ })
    }
    Write-Dbg ("databáze: " + ($dbs -join ', '))
    if ($dbs.Count -eq 0) {
        Show-Note 'Nenašla se databáze Google Drive for desktop. Je aplikace nainstalovaná a přihlášená?'
        exit 1
    }

    $chain = @(); $origFolder = $false
    foreach ($db in $dbs) {
        try { $chain = Get-Chain $db "id = '$fileId'" } catch { Write-Dbg "chyba v $db : $($_.Exception.Message)"; continue }
        if ($chain.Count -gt 0) {
            $origFolder = $chain[-1].IsFolder
            if ($chain.Count -eq 1) {
                # Položka bez rodiče (např. „Sdíleno se mnou“) – zkus zástupce v Mém disku.
                try {
                    $sc = Invoke-Sql $db "SELECT shortcut_stable_id FROM shortcut_details WHERE target_stable_id = $($chain[0].StableId) LIMIT 1;"
                    if ($sc.Count -gt 0 -and $sc[0][0]) {
                        Write-Dbg "položka nemá rodiče, používám zástupce stable_id=$($sc[0][0])"
                        $chain = Get-Chain $db "stable_id = $($sc[0][0])"
                    }
                } catch { }
            }
            break
        }
    }

    if ($chain.Count -eq 0) {
        Show-Note 'Soubor z odkazu není v Google Drive na tomhle počítači (může být jen sdílený s tebou, nebo patří jinému účtu).'
        exit 2
    }
    $item = $chain[-1]
    Write-Dbg ("řetězec: " + (($chain | ForEach-Object { $_.Title }) -join ' / '))
    Write-Dbg "mime: $($item.Mime), složka: $origFolder, v koši: $($item.Trashed)"

    if ($item.Trashed) { Show-Note "Soubor „$($item.Title)“ je v koši Google Drive."; exit 3 }
    if ($chain.Count -eq 1) {
        Show-Note "„$($item.Title)“ je jen sdílený s tebou a na disku není. Přidej si ho zástupcem do Mého disku."
        exit 2
    }

    # --------------------------------------------------- 3) kořeny disku
    $bases = @()
    if ($env:DRIVE_ODKAZ_ROOTS) {
        $bases = @($env:DRIVE_ODKAZ_ROOTS -split ';' | Where-Object { $_ })
    } else {
        $rootNames = @('My Drive', 'Můj disk', 'Shared drives', 'Sdílené disky')
        foreach ($d in [System.IO.DriveInfo]::GetDrives()) {
            if ($d.DriveType -eq 'CDRom') { continue }
            try {
                if (-not $d.IsReady) { continue }
                $isG = ($d.VolumeLabel -like '*Google*')
                if (-not $isG) {
                    foreach ($rn in $rootNames) { if (Test-Path -LiteralPath (Join-Path $d.RootDirectory.FullName $rn)) { $isG = $true; break } }
                }
                if ($isG) { $bases += $d.RootDirectory.FullName }
            } catch { }
        }
        $legacy = Join-Path $env:USERPROFILE 'Google Drive'
        if (Test-Path -LiteralPath $legacy) { $bases += $legacy }
    }
    Write-Dbg ("kořeny: " + ($bases -join ', '))
    if ($bases.Count -eq 0) { Show-Note 'Nenašel se disk Google Drive v Průzkumníku.'; exit 1 }

    # --------------------------------------------------- 4) složení cesty
    $gext = @{
        'application/vnd.google-apps.document'     = '.gdoc'
        'application/vnd.google-apps.spreadsheet'  = '.gsheet'
        'application/vnd.google-apps.presentation' = '.gslides'
        'application/vnd.google-apps.drawing'      = '.gdraw'
        'application/vnd.google-apps.form'         = '.gform'
        'application/vnd.google-apps.site'         = '.gsite'
        'application/vnd.google-apps.map'          = '.gmap'
        'application/vnd.google-apps.jam'          = '.gjam'
        'application/vnd.google-apps.script'       = '.gscript'
    }

    function Get-Canon([string]$s) {
        $s = $s.Normalize([System.Text.NormalizationForm]::FormC).ToLowerInvariant()
        $s = [regex]::Replace($s, '[\\/:*?"<>|]', '_')
        return $s.TrimEnd(' ', '.')
    }

    function Resolve-Child([string]$dir, $node) {
        $title = $node.Title
        $cands = @()
        if ($gext.ContainsKey($node.Mime)) { $cands += ($title + $gext[$node.Mime]) }
        $cands += $title
        $cands += [regex]::Replace($title, '[\\/:*?"<>|]', '_')
        foreach ($c in $cands) {
            if (-not $c) { continue }
            $p = Join-Path $dir $c
            if (Test-Path -LiteralPath $p) { return $p }
        }
        # Volné porovnání (velikost písmen, diakritika, nepovolené znaky)
        $key = Get-Canon $title
        $isGoogle = $node.Mime -like 'application/vnd.google-apps.*'
        try { $entries = @(Get-ChildItem -LiteralPath $dir -Force -ErrorAction Stop) } catch { return $null }
        foreach ($e in $entries) {
            $k = Get-Canon $e.Name
            if ($k -eq $key) { return $e.FullName }
            if ($isGoogle -and (($k -replace '\.g[a-z]+$', '') -eq $key)) { return $e.FullName }
        }
        return $null
    }

    # Řetězec začíná virtuálním kořenem a „Můj disk“ / sdíleným diskem; v Průzkumníku
    # jsou kořenové složky přeložené. Zkoušíme proto přeskočit 0–2 první položky
    # a ukotvit zbytek v kořeni disku nebo v jeho podsložkách.
    $total = $chain.Count
    $found = $null; $bestPath = $null; $bestCount = 0
    $maxK = [Math]::Min(3, $total)
    :outer for ($k = 1; $k -le $maxK; $k++) {
        $need = $total - $k + 1
        foreach ($b in $bases) {
            $anchors = @($b)
            try { $anchors += @(Get-ChildItem -LiteralPath $b -Directory -Force -ErrorAction Stop | ForEach-Object { $_.FullName }) } catch { }
            foreach ($a in $anchors) {
                $cur = $a; $n = 0
                for ($i = $k - 1; $i -lt $total; $i++) {
                    $next = Resolve-Child $cur $chain[$i]
                    if (-not $next) { break }
                    $cur = $next; $n++
                }
                Write-Dbg "  kotva $(Split-Path -Leaf $a) od „$($chain[$k-1].Title)“: shoda $n/$need"
                if ($n -eq $need) { $found = $cur; break outer }
                if ($n -gt $bestCount) { $bestCount = $n; $bestPath = $cur }
            }
        }
    }

    # --------------------------------------------------- 5) otevření
    if ($found) {
        Write-Dbg "nalezeno: $found"
        if ($origFolder -and (Test-Path -LiteralPath $found -PathType Container)) {
            Open-Folder $found
        } else {
            $ok = $false
            try { $ok = [DriveOdkazSqlite]::Reveal($found) } catch { }
            if (-not $ok) { Start-Process -FilePath 'explorer.exe' -ArgumentList ('/select,"' + $found + '"') }
        }
        exit 0
    }
    if ($bestCount -gt 0 -and (Test-Path -LiteralPath $bestPath -PathType Container)) {
        Write-Dbg "částečná shoda: $bestPath"
        Open-Folder $bestPath
        Show-Note "„$($item.Title)“ se nepodařilo najít přesně, otevírám nejbližší složku."
        exit 4
    }
    Show-Note "Cestu k „$($item.Title)“ se nepodařilo dohledat na disku."
    exit 4
}
catch {
    Show-Note ("Chyba: " + $_.Exception.Message)
    exit 9
}
finally {
    if ($script:TempDir -and (Test-Path -LiteralPath $script:TempDir)) {
        Remove-Item -LiteralPath $script:TempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
