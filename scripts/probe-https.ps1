param(
    [Parameter(Mandatory)][string]$Label,
    [ValidateRange(1,5)][int]$Repetitions = 2,
    [ValidateSet('auto','4','6')][string]$IpVersion = 'auto',
    [ValidateSet('HEAD','GET')][string]$Method = 'HEAD',
    [switch]$IncludeApi
)
$ErrorActionPreference = 'Stop'
$targets = @('https://www.cloudflare.com/','https://discord.com/','https://www.roblox.com/')
if ($IncludeApi) { $targets += @('https://discord.com/api/v10/gateway','https://users.roblox.com/v1/users/1') }
$results = foreach ($url in $targets) {
    for ($attempt=1; $attempt -le $Repetitions; $attempt++) {
        $arguments = @('--noproxy','*','--silent','--show-error','--output','NUL','--http1.1','--connect-timeout','6','--max-time','12','--write-out','%{json}')
        if ($Method -eq 'HEAD') { $arguments += '--head' }
        if ($IpVersion -ne 'auto') { $arguments += "-$IpVersion" }
        $raw = & curl.exe @arguments -- $url 2>$null
        $code = $LASTEXITCODE
        $data = if ($raw) { $raw | ConvertFrom-Json } else { $null }
        [pscustomobject]@{
            Mode=$Label; Url=$url; Attempt=$attempt; IpVersion=$IpVersion; Method=$Method; Exit=$code
            HTTP=$data.http_code; TLSSeconds=$data.time_appconnect
            TotalSeconds=$data.time_total; Error=$data.errormsg
        }
    }
}
# Only fixed public test destinations and timings are emitted. No body, cookies,
# headers, local address, remote IP, account data or TLS secrets are retained.
$results | ConvertTo-Json -Depth 3
