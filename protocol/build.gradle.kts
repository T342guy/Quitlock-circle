// What a phone and a Circle server say to each other. No server code and no
// networking, so the Android app can use it as it is (docs/protocol.md).
plugins {
    alias(libs.plugins.kotlin.jvm)
}

dependencies {
    api(project(":core"))
    implementation(libs.bouncycastle)
    implementation(libs.tracemark)
    testImplementation(kotlin("test"))
}
