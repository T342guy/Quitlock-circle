import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.dsl.KotlinJvmProjectExtension

plugins {
    alias(libs.plugins.kotlin.jvm) apply false
}

val javaVersion = libs.versions.java.get()
val sharedJavaVersion = libs.versions.android.java.get()

/** Modules the Android app uses, or will use: built for its Java version. */
val shared = setOf("core", "protocol")

subprojects {
    plugins.withId("org.jetbrains.kotlin.jvm") {
        val target = if (name in shared) sharedJavaVersion else javaVersion
        extensions.configure<KotlinJvmProjectExtension> {
            jvmToolchain(javaVersion.toInt())
            compilerOptions {
                jvmTarget.set(JvmTarget.fromTarget(target))
                allWarningsAsErrors.set(true)
            }
        }
        extensions.configure<JavaPluginExtension> {
            sourceCompatibility = JavaVersion.toVersion(target)
            targetCompatibility = JavaVersion.toVersion(target)
        }
        tasks.withType<Test>().configureEach {
            useJUnitPlatform()
            // sqlite-jdbc loads its own native library.
            jvmArgs("--enable-native-access=ALL-UNNAMED")
        }
    }
}

// :core lives in QuitLock's checkout. Nothing here may write there.
project(":core") {
    layout.buildDirectory.set(rootProject.layout.buildDirectory.dir("core"))

    plugins.withId("org.jetbrains.kotlin.jvm") {
        val vectors = projectDir.resolve("../../protocol/vectors").canonicalFile
        // Its own test task looks for the shared vectors beside its own root
        // project, which this is not. The same tests run here with the right path.
        tasks.named("test") { enabled = false }
        val tests = the<SourceSetContainer>()["test"]
        val sharedVectors = tasks.register<Test>("sharedVectors") {
            group = "verification"
            description = "QuitLock's own tests and shared vectors, on this project's Kotlin and Java."
            testClassesDirs = tests.output.classesDirs
            classpath = tests.runtimeClasspath
            inputs.dir(vectors).withPropertyName("vectors")
            systemProperty("quitlock.vectors", vectors.absolutePath)
        }
        tasks.named("check") { dependsOn(sharedVectors) }
    }
}
