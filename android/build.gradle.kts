buildscript {
    dependencies {
        // AGP 9 embarque Kotlin : on aligne sa version sur celle du catalogue
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:${libs.versions.kotlin.get()}")
    }
}

plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.compose) apply false
}
