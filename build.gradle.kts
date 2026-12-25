import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.dsl.KotlinJvmProjectExtension

plugins {
    alias(libs.plugins.kotlin.jvm) apply false
}

val javaVersion = libs.versions.java.get()

subprojects {
    plugins.withId("org.jetbrains.kotlin.jvm") {
        extensions.configure<KotlinJvmProjectExtension> {
            jvmToolchain(javaVersion.toInt())
            compilerOptions {
                jvmTarget.set(JvmTarget.fromTarget(javaVersion))
                allWarningsAsErrors.set(true)
            }
        }
        extensions.configure<JavaPluginExtension> {
            sourceCompatibility = JavaVersion.toVersion(javaVersion)
            targetCompatibility = JavaVersion.toVersion(javaVersion)
        }
        tasks.withType<Test>().configureEach {
            useJUnitPlatform()
            // sqlite-jdbc loads its own native library.
            jvmArgs("--enable-native-access=ALL-UNNAMED")
        }
    }
}

// These live in QuitLock's checkout. Nothing here may write there.
for (name in listOf("core", "protocol")) project(":$name") {
    layout.buildDirectory.set(rootProject.layout.buildDirectory.dir(name))
}

project(":core") {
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
