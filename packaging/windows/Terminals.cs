// For the tests: the terminals on screen that were not there the last time.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Terminals {
    delegate bool Each(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder text, int size);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
    static readonly HashSet<IntPtr> seen = new HashSet<IntPtr>();

    public static string Look() {
        string found = "";
        EnumWindows((window, data) => {
            var name = new StringBuilder(200);
            GetClassName(window, name, 200);
            string kind = name.ToString();
            if ((kind == "ConsoleWindowClass" || kind == "CASCADIA_HOSTING_WINDOW_CLASS") && IsWindowVisible(window) && seen.Add(window)) {
                var title = new StringBuilder(200);
                GetWindowText(window, title, 200);
                found += kind + " " + title + "; ";
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
