/* A config and its changes in plain words. The same words as QuitLock's app (its ConfigWords.kt). */
package org.quitlock.circle.server.words

import org.quitlock.core.Config
import org.quitlock.core.ConfigChange
import org.quitlock.core.DelayTier
import org.quitlock.core.InstallPolicy
import org.quitlock.core.Setting

object ConfigWords {
    fun settingName(setting: Setting): String = when (setting) {
        Setting.DNS_HOST -> "DNS filter"
        Setting.DNS_FALLBACK -> "Fallback DNS filter"
        Setting.DELAY_TIER -> "Delay"
        Setting.INSTALL_POLICY -> "Installs"
        Setting.TRUSTED_INSTALLERS -> "Trusted app stores"
        Setting.APP_BLOCKLIST -> "Blocked apps"
        Setting.APP_ALLOWLIST -> "Allowed apps"
        Setting.BROWSER_ALLOWLIST -> "Allowed browsers"
        Setting.SAFESEARCH -> "SafeSearch"
        Setting.NO_INCOGNITO -> "No incognito"
        Setting.SAFE_SITES -> "Block adult sites in Chrome"
        Setting.URL_BLOCKLIST -> "Blocked sites"
        Setting.URL_ALLOWLIST -> "Allowed sites"
        Setting.UNKNOWN -> "A setting this version does not know"
    }

    fun policyName(policy: InstallPolicy): String = when (policy) {
        InstallPolicy.OPEN -> "Any app"
        InstallPolicy.TRUSTED_INSTALLERS -> "Only apps from trusted app stores"
        InstallPolicy.APPROVAL_REQUIRED -> "Only apps on the allowlist"
    }

    fun onOff(on: Boolean): String = if (on) "On" else "Off"

    /** "Blocked apps: adds com.example". Whether it tightens is shown apart. */
    fun describe(change: ConfigChange): String {
        val value = when (change.setting) {
            Setting.DELAY_TIER -> DelayTier.entries.firstOrNull { it.wire == change.value }?.let(::tierText) ?: change.value
            Setting.INSTALL_POLICY -> InstallPolicy.entries.firstOrNull { it.wire == change.value }?.let(::policyName) ?: change.value
            Setting.SAFESEARCH, Setting.NO_INCOGNITO, Setting.SAFE_SITES -> onOff(change.value == "on")
            Setting.DNS_FALLBACK -> change.value.ifEmpty { "None" }
            else -> change.value
        }
        val what = when (change.op) {
            ConfigChange.Op.ADDED -> "adds $value"
            ConfigChange.Op.REMOVED -> "removes $value"
            ConfigChange.Op.SET -> if (change.setting == Setting.UNKNOWN) "" else "now $value"
        }
        return if (what.isEmpty()) settingName(change.setting) else "${settingName(change.setting)}: $what"
    }

    /** Every setting, as name and values, in the order of the config file. A list with nothing in it has no values. */
    fun facts(config: Config): List<Pair<String, List<String>>> = listOf(
        Setting.DNS_HOST to listOf(config.dnsHost),
        Setting.DNS_FALLBACK to listOf(config.dnsFallback ?: "None"),
        Setting.DELAY_TIER to listOf(tierText(config.delayTier)),
        Setting.INSTALL_POLICY to listOf(policyName(config.installPolicy)),
        Setting.TRUSTED_INSTALLERS to config.trustedInstallers.sorted(),
        Setting.APP_BLOCKLIST to config.appBlocklist.sorted(),
        Setting.APP_ALLOWLIST to config.appAllowlist.sorted(),
        Setting.BROWSER_ALLOWLIST to config.browserAllowlist.sorted(),
        Setting.SAFESEARCH to listOf(onOff(config.forceSafeSearch)),
        Setting.NO_INCOGNITO to listOf(onOff(config.disableIncognito)),
        Setting.SAFE_SITES to listOf(onOff(config.safeSites)),
        Setting.URL_BLOCKLIST to config.urlBlocklist.sorted(),
        Setting.URL_ALLOWLIST to config.urlAllowlist.sorted(),
    ).map { (setting, values) -> settingName(setting) to values }
}
