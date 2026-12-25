// A simulated phone: QuitLock's real rules, with storage in memory and a clock
// that can be moved. For tests and for trying a server by hand; never for real use.
plugins {
    alias(libs.plugins.kotlin.jvm)
    application
}

application {
    mainClass.set("org.quitlock.circle.simphone.MainKt")
    applicationName = "simphone"
}

dependencies {
    api(project(":protocol"))
    implementation(libs.bouncycastle)
    implementation(libs.tracemark)
    testImplementation(kotlin("test"))
}

tasks.named<JavaExec>("run") { standardInput = System.`in` }
