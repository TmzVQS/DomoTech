package app.entrepot.apps.data

import android.content.Context
import android.content.pm.PackageManager
import android.graphics.drawable.Drawable

/** Ce qui est installé sur le téléphone. */
object Installed {
    data class Info(val version: String, val installedAt: Long, val updatedAt: Long, val installer: String?)

    fun info(context: Context, pkg: String?): Info? {
        if (pkg == null) return null
        return try {
            val pm = context.packageManager
            val p = pm.getPackageInfo(pkg, 0)
            val installer = runCatching { pm.getInstallSourceInfo(pkg).installingPackageName }.getOrNull()
            Info(p.versionName ?: "?", p.firstInstallTime, p.lastUpdateTime, installer)
        } catch (_: PackageManager.NameNotFoundException) { null }
    }

    fun label(context: Context, pkg: String?): String? = pkg?.let {
        runCatching { context.packageManager.run { getApplicationLabel(getApplicationInfo(it, 0)).toString() } }.getOrNull()
    }

    fun icon(context: Context, pkg: String?): Drawable? = pkg?.let { runCatching { context.packageManager.getApplicationIcon(it) }.getOrNull() }
}
