# A text field of another program, with the keyboard of someone who writes Polish: what is typed in it goes to a file.
param([string]$File)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Board {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr LoadKeyboardLayoutW(string id, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr GetKeyboardLayout(uint thread);
}
'@
$form = New-Object System.Windows.Forms.Form
$form.Text = 'Typing'; $form.StartPosition = 'Manual'; $form.Left = 220; $form.Top = 160; $form.Width = 560; $form.Height = 200; $form.TopMost = $true
$box = New-Object System.Windows.Forms.TextBox
$box.Multiline = $true; $box.Dock = 'Fill'; $box.Font = New-Object System.Drawing.Font('Segoe UI', 20)
$form.Controls.Add($box)
$utf8 = New-Object System.Text.UTF8Encoding $false
$write = { [IO.File]::WriteAllText($File, $box.Text, $utf8) }
$box.Add_TextChanged($write)
$form.Add_Shown({
    [void][Board]::LoadKeyboardLayoutW('00000415', 1)
    [IO.File]::WriteAllText("$File.keyboard", ('{0:X}' -f [Board]::GetKeyboardLayout(0).ToInt64()), $utf8)
    $form.Activate(); [void]$box.Focus()
    & $write
})
[System.Windows.Forms.Application]::Run($form)
