// The Circle server: the phones' endpoint, storage and the web pages.
plugins {
    alias(libs.plugins.kotlin.jvm)
    application
}

application {
    mainClass.set("org.quitlock.circle.server.MainKt")
    applicationName = "circle"
    applicationDefaultJvmArgs = listOf(
        // sqlite-jdbc is native code.
        "--enable-native-access=ALL-UNNAMED",
        // Enough for a group, and small enough for a Raspberry Pi: hashing a password takes 64 MB of it.
        "-Xmx256m",
        "-XX:+UseSerialGC",
        // Ktor logs through SLF4J. Its warnings go to the console; the rest is Tracemark's.
        "-Dorg.slf4j.simpleLogger.defaultLogLevel=warn",
    )
}

dependencies {
    implementation(project(":protocol"))
    implementation(libs.bouncycastle)
    implementation(libs.ktor.server.core)
    implementation(libs.ktor.server.cio)
    implementation(libs.kotlinx.html)
    implementation(libs.sqlite.jdbc)
    implementation(libs.tracemark)
    implementation(libs.tracemark.coroutines)
    implementation(libs.tracemark.otlp)
    runtimeOnly(libs.slf4j.simple)
    testImplementation(kotlin("test"))
    testImplementation(project(":simphone"))
}

tasks.processResources {
    // For Version.kt: both are in gradle.properties.
    val about = mapOf("version" to project.version.toString(), "source" to providers.gradleProperty("source").get())
    inputs.properties(about)
    filesMatching("circle.properties") { expand(about) }
}

/**
 * SQLite's native library for each architecture the container image is made for.
 * sqlite-jdbc would otherwise unpack it to a temporary folder at each start,
 * and the container has none that it may run code from.
 */
val nativeLibraries = tasks.register<Sync>("nativeLibraries") {
    val sqlite = configurations.runtimeClasspath.map { files -> files.single { it.name.startsWith("sqlite-jdbc") } }
    // As containers name them, and as sqlite-jdbc does.
    for ((container, jdbc) in mapOf("amd64" to "x86_64", "arm64" to "aarch64")) from(sqlite.map(::zipTree)) {
        include("org/sqlite/native/Linux/$jdbc/libsqlitejdbc.so")
        eachFile { relativePath = RelativePath(true, container, name) }
        includeEmptyDirs = false
    }
    into(layout.buildDirectory.dir("native"))
}

/** QuitLock's licence, for its modules in the image. Its checkout is outside what the image may copy from. */
val quitlockLicense = tasks.register<Copy>("quitlockLicense") {
    from(rootDir.resolve(providers.gradleProperty("quitlock.dir").get()).resolve("LICENSE"))
    into(layout.buildDirectory.dir("licenses"))
    rename { "LICENSE-quitlock" }
}

tasks.register("container") {
    description = "Everything the Dockerfile copies into the image."
    group = "distribution"
    dependsOn(tasks.installDist, nativeLibraries, quitlockLicense)
    val dockerfile = rootProject.file("Dockerfile")
    val image = "eclipse-temurin:${libs.versions.java.get()}-jre"
    doLast { check(image in dockerfile.readText()) { "The Dockerfile must start from $image, the Java this is built for (gradle/libs.versions.toml)." } }
}

// The browser scripts, against QuitLock's shared vectors. They need Node 22 or newer.
val scriptTest = tasks.register<Exec>("scriptTest") {
    description = "Tests the browser scripts with Node."
    group = "verification"
    workingDir = projectDir
    environment("QUITLOCK_DIR", rootDir.resolve(providers.gradleProperty("quitlock.dir").get()).path)
    commandLine("node", "--test", "src/test/js/keys.test.js", "src/test/js/phrase.test.js")
}

tasks.check { dependsOn(scriptTest) }
