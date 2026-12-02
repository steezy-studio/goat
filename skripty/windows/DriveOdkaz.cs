// Drive odkaz – malý spouštěč pro Windows (instalátor ho zkompiluje do DriveOdkaz.exe)
//
//  DriveOdkaz.exe                 → spustí drive-odkaz.ps1 bez blikajícího okna
//                                   (používá klávesová zkratka)
//  DriveOdkaz.exe <odkaz>         → totéž s odkazem jako parametrem
//  DriveOdkaz.exe chrome-extension://…  → most pro rozšíření prohlížeče
//                                   (Chrome/Edge native messaging: zpráva {"url":"…"})
using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;

public static class DriveOdkazApp
{
    static Process RunScript(string link, bool quiet)
    {
        string dir = AppDomain.CurrentDomain.BaseDirectory;
        string script = Path.Combine(dir, "drive-odkaz.ps1");
        string ps = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System),
                                 @"WindowsPowerShell\v1.0\powershell.exe");
        string args = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"" + script + "\"";
        if (!string.IsNullOrEmpty(link))
            args += " -Link \"" + link.Replace("\"", "%22") + "\"";

        ProcessStartInfo psi = new ProcessStartInfo(ps, args);
        psi.UseShellExecute = false;
        psi.CreateNoWindow = true;
        psi.WindowStyle = ProcessWindowStyle.Hidden;
        psi.WorkingDirectory = dir;
        if (quiet)
        {
            // V režimu mostu nesmí nic jiného psát do výstupu, který čte prohlížeč.
            psi.RedirectStandardInput = true;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
        }
        Process p = Process.Start(psi);
        if (quiet)
        {
            p.StandardInput.Close();
            p.OutputDataReceived += delegate { };
            p.ErrorDataReceived += delegate { };
            p.BeginOutputReadLine();
            p.BeginErrorReadLine();
        }
        return p;
    }

    static byte[] ReadExact(Stream s, int n)
    {
        byte[] b = new byte[n];
        int o = 0;
        while (o < n)
        {
            int r = s.Read(b, o, n - o);
            if (r <= 0) return null;
            o += r;
        }
        return b;
    }

    static int Host()
    {
        Stream stdin = Console.OpenStandardInput();
        Stream stdout = Console.OpenStandardOutput();

        byte[] lenBytes = ReadExact(stdin, 4);
        if (lenBytes == null) return 1;
        int len = BitConverter.ToInt32(lenBytes, 0);
        if (len <= 0 || len > 1024 * 1024) return 1;
        byte[] msgBytes = ReadExact(stdin, len);
        if (msgBytes == null) return 1;
        string msg = Encoding.UTF8.GetString(msgBytes);

        string url = "";
        Match m = Regex.Match(msg, "\"url\"\\s*:\\s*\"((?:[^\"\\\\]|\\\\.)*)\"");
        if (m.Success) url = Regex.Unescape(m.Groups[1].Value);

        int code = 1;
        if (url.Length > 0)
        {
            Process p = RunScript(url, true);
            if (p.WaitForExit(30000)) code = p.ExitCode; else code = 0;
        }

        string reply = code == 0 ? "{\"ok\":true}" : "{\"ok\":false,\"code\":" + code + "}";
        byte[] r = Encoding.UTF8.GetBytes(reply);
        stdout.Write(BitConverter.GetBytes(r.Length), 0, 4);
        stdout.Write(r, 0, r.Length);
        stdout.Flush();
        return 0;
    }

    [STAThread]
    public static int Main(string[] args)
    {
        try
        {
            if (args.Length > 0 && args[0].StartsWith("chrome-extension://", StringComparison.OrdinalIgnoreCase))
                return Host();
            RunScript(args.Length > 0 ? args[0] : null, false);
            return 0;
        }
        catch
        {
            return 1;
        }
    }
}
