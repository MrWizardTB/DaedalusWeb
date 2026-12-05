//! JVM starters (the Java edition): libraries, Maven, Quarkus, Kotlin
//! Spring Boot, Groovy scripts.

use super::Starter;

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Java Library",
        subtitle: "Java 21 · Gradle · JUnit 5",
        language: "Java",
        build: "Gradle (Kotlin DSL)",
        default_name: "java-library",
        files: &[
            ("settings.gradle.kts", "rootProject.name = \"{{kebab}}\"\n"),
            (
                "build.gradle.kts",
                r##"plugins {
    `java-library`
}

repositories {
    mavenCentral()
}

java {
    toolchain {
        languageVersion = JavaLanguageVersion.of(21)
    }
}

dependencies {
    testImplementation(platform("org.junit:junit-bom:5.11.0"))
    testImplementation("org.junit.jupiter:junit-jupiter")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

tasks.test {
    useJUnitPlatform()
}
"##,
            ),
            (
                "src/main/java/{{snake}}/Greeter.java",
                "package {{snake}};\n\n/** Greetings. */\npublic final class Greeter {\n    private Greeter() {}\n\n    /** A greeting for {@code name}. */\n    public static String greeting(String name) {\n        return \"Hello, \" + name + \"!\";\n    }\n}\n",
            ),
        ],
        tests: &[(
            "src/test/java/{{snake}}/GreeterTest.java",
            "package {{snake}};\n\nimport static org.junit.jupiter.api.Assertions.assertEquals;\n\nimport org.junit.jupiter.api.Test;\n\nclass GreeterTest {\n    @Test\n    void greetsByName() {\n        assertEquals(\"Hello, Ada!\", Greeter.greeting(\"Ada\"));\n    }\n}\n",
        )],
        run: Some("gradle build"),
        test_run: Some("gradle test"),
        gitignore: ".gradle/\nbuild/\n",
        main: "src/main/java/{{snake}}/Greeter.java",
    },
    Starter {
        title: "Maven Java Application",
        subtitle: "Java 21 · Maven · JUnit 5",
        language: "Java",
        build: "Maven",
        default_name: "maven-app",
        files: &[
            (
                "pom.xml",
                r##"<?xml version="1.0" encoding="UTF-8"?>
<project xmlns="http://maven.apache.org/POM/4.0.0"
         xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
         xsi:schemaLocation="http://maven.apache.org/POM/4.0.0 https://maven.apache.org/xsd/maven-4.0.0.xsd">
  <modelVersion>4.0.0</modelVersion>

  <groupId>com.example</groupId>
  <artifactId>{{kebab}}</artifactId>
  <version>0.1.0</version>

  <properties>
    <maven.compiler.release>21</maven.compiler.release>
    <project.build.sourceEncoding>UTF-8</project.build.sourceEncoding>
    <exec.mainClass>{{snake}}.App</exec.mainClass>
  </properties>

  <dependencies>
    <dependency>
      <groupId>org.junit.jupiter</groupId>
      <artifactId>junit-jupiter</artifactId>
      <version>5.11.0</version>
      <scope>test</scope>
    </dependency>
  </dependencies>

  <build>
    <plugins>
      <plugin>
        <groupId>org.apache.maven.plugins</groupId>
        <artifactId>maven-surefire-plugin</artifactId>
        <version>3.5.0</version>
      </plugin>
      <plugin>
        <groupId>org.codehaus.mojo</groupId>
        <artifactId>exec-maven-plugin</artifactId>
        <version>3.4.1</version>
      </plugin>
    </plugins>
  </build>
</project>
"##,
            ),
            (
                "src/main/java/{{snake}}/App.java",
                "package {{snake}};\n\npublic class App {\n    static String greeting(String name) {\n        return \"Hello, \" + name + \"!\";\n    }\n\n    public static void main(String[] args) {\n        System.out.println(greeting(\"{{name}}\"));\n    }\n}\n",
            ),
        ],
        tests: &[(
            "src/test/java/{{snake}}/AppTest.java",
            "package {{snake}};\n\nimport static org.junit.jupiter.api.Assertions.assertEquals;\n\nimport org.junit.jupiter.api.Test;\n\nclass AppTest {\n    @Test\n    void greetsByName() {\n        assertEquals(\"Hello, Ada!\", App.greeting(\"Ada\"));\n    }\n}\n",
        )],
        run: Some("mvn -q compile exec:java"),
        test_run: Some("mvn -q test"),
        gitignore: "target/\n",
        main: "src/main/java/{{snake}}/App.java",
    },
    Starter {
        title: "Quarkus REST Service",
        subtitle: "Java 21 · Maven · Quarkus 3",
        language: "Java",
        build: "Maven",
        default_name: "quarkus-service",
        files: &[
            (
                "pom.xml",
                r##"<?xml version="1.0" encoding="UTF-8"?>
<project xmlns="http://maven.apache.org/POM/4.0.0"
         xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
         xsi:schemaLocation="http://maven.apache.org/POM/4.0.0 https://maven.apache.org/xsd/maven-4.0.0.xsd">
  <modelVersion>4.0.0</modelVersion>

  <groupId>com.example</groupId>
  <artifactId>{{kebab}}</artifactId>
  <version>0.1.0</version>

  <properties>
    <maven.compiler.release>21</maven.compiler.release>
    <project.build.sourceEncoding>UTF-8</project.build.sourceEncoding>
    <quarkus.platform.version>3.15.1</quarkus.platform.version>
  </properties>

  <dependencyManagement>
    <dependencies>
      <dependency>
        <groupId>io.quarkus.platform</groupId>
        <artifactId>quarkus-bom</artifactId>
        <version>${quarkus.platform.version}</version>
        <type>pom</type>
        <scope>import</scope>
      </dependency>
    </dependencies>
  </dependencyManagement>

  <dependencies>
    <dependency>
      <groupId>io.quarkus</groupId>
      <artifactId>quarkus-rest</artifactId>
    </dependency>
    <dependency>
      <groupId>io.quarkus</groupId>
      <artifactId>quarkus-junit5</artifactId>
      <scope>test</scope>
    </dependency>
    <dependency>
      <groupId>io.rest-assured</groupId>
      <artifactId>rest-assured</artifactId>
      <scope>test</scope>
    </dependency>
  </dependencies>

  <build>
    <plugins>
      <plugin>
        <groupId>io.quarkus.platform</groupId>
        <artifactId>quarkus-maven-plugin</artifactId>
        <version>${quarkus.platform.version}</version>
        <extensions>true</extensions>
        <executions>
          <execution>
            <goals>
              <goal>build</goal>
              <goal>generate-code</goal>
              <goal>generate-code-tests</goal>
            </goals>
          </execution>
        </executions>
      </plugin>
      <plugin>
        <groupId>org.apache.maven.plugins</groupId>
        <artifactId>maven-surefire-plugin</artifactId>
        <version>3.5.0</version>
        <configuration>
          <systemPropertyVariables>
            <java.util.logging.manager>org.jboss.logmanager.LogManager</java.util.logging.manager>
          </systemPropertyVariables>
        </configuration>
      </plugin>
    </plugins>
  </build>
</project>
"##,
            ),
            (
                "src/main/java/{{snake}}/GreetingResource.java",
                r##"package {{snake}};

import jakarta.ws.rs.GET;
import jakarta.ws.rs.Path;
import jakarta.ws.rs.PathParam;
import jakarta.ws.rs.Produces;
import jakarta.ws.rs.core.MediaType;

@Path("/hello")
public class GreetingResource {
    @GET
    @Produces(MediaType.TEXT_PLAIN)
    public String hello() {
        return "Hello from {{name}}!";
    }

    @GET
    @Path("/{name}")
    @Produces(MediaType.TEXT_PLAIN)
    public String helloName(@PathParam("name") String name) {
        return "Hello, " + name + "!";
    }
}
"##,
            ),
            (
                "src/main/resources/application.properties",
                "quarkus.http.port=8080\n",
            ),
        ],
        tests: &[(
            "src/test/java/{{snake}}/GreetingResourceTest.java",
            r##"package {{snake}};

import static io.restassured.RestAssured.given;
import static org.hamcrest.CoreMatchers.is;

import io.quarkus.test.junit.QuarkusTest;
import org.junit.jupiter.api.Test;

@QuarkusTest
class GreetingResourceTest {
    @Test
    void greetsByName() {
        given().when().get("/hello/Ada").then().statusCode(200).body(is("Hello, Ada!"));
    }
}
"##,
        )],
        run: Some("mvn quarkus:dev"),
        test_run: Some("mvn -q test"),
        gitignore: "target/\n",
        main: "src/main/java/{{snake}}/GreetingResource.java",
    },
    Starter {
        title: "Kotlin Spring Boot",
        subtitle: "Kotlin · Gradle · Spring Boot 3",
        language: "Kotlin",
        build: "Gradle (Kotlin DSL)",
        default_name: "spring-kotlin",
        files: &[
            ("settings.gradle.kts", "rootProject.name = \"{{kebab}}\"\n"),
            (
                "build.gradle.kts",
                r##"plugins {
    kotlin("jvm") version "2.0.21"
    kotlin("plugin.spring") version "2.0.21"
    id("org.springframework.boot") version "3.3.4"
    id("io.spring.dependency-management") version "1.1.6"
}

repositories {
    mavenCentral()
}

kotlin {
    jvmToolchain(21)
}

dependencies {
    implementation("org.springframework.boot:spring-boot-starter-web")
    implementation("com.fasterxml.jackson.module:jackson-module-kotlin")
    implementation("org.jetbrains.kotlin:kotlin-reflect")
    testImplementation("org.springframework.boot:spring-boot-starter-test")
    testImplementation("org.jetbrains.kotlin:kotlin-test-junit5")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

tasks.withType<Test> {
    useJUnitPlatform()
}
"##,
            ),
            (
                "src/main/kotlin/{{snake}}/Application.kt",
                r##"package {{snake}}

import org.springframework.boot.autoconfigure.SpringBootApplication
import org.springframework.boot.runApplication
import org.springframework.web.bind.annotation.GetMapping
import org.springframework.web.bind.annotation.PathVariable
import org.springframework.web.bind.annotation.RestController

@SpringBootApplication
class Application

@RestController
class GreetingController {
    @GetMapping("/")
    fun index() = "Hello from {{name}}!"

    @GetMapping("/hello/{name}")
    fun hello(@PathVariable name: String) = "Hello, $name!"
}

fun main(args: Array<String>) {
    runApplication<Application>(*args)
}
"##,
            ),
        ],
        tests: &[(
            "src/test/kotlin/{{snake}}/GreetingControllerTest.kt",
            "package {{snake}}\n\nimport kotlin.test.Test\nimport kotlin.test.assertEquals\n\nclass GreetingControllerTest {\n    @Test\n    fun greetsByName() {\n        assertEquals(\"Hello, Ada!\", GreetingController().hello(\"Ada\"))\n    }\n}\n",
        )],
        run: Some("gradle bootRun"),
        test_run: Some("gradle test"),
        gitignore: ".gradle/\nbuild/\n.kotlin/\n",
        main: "src/main/kotlin/{{snake}}/Application.kt",
    },
    Starter {
        title: "Kotlin Library",
        subtitle: "Kotlin · Gradle · kotlin.test",
        language: "Kotlin",
        build: "Gradle (Kotlin DSL)",
        default_name: "kotlin-library",
        files: &[
            ("settings.gradle.kts", "rootProject.name = \"{{kebab}}\"\n"),
            (
                "build.gradle.kts",
                r##"plugins {
    kotlin("jvm") version "2.0.21"
    `java-library`
}

repositories {
    mavenCentral()
}

kotlin {
    jvmToolchain(21)
}

dependencies {
    testImplementation(kotlin("test"))
}

tasks.test {
    useJUnitPlatform()
}
"##,
            ),
            (
                "src/main/kotlin/{{snake}}/Greeter.kt",
                "package {{snake}}\n\n/** A greeting for [name]. */\nfun greeting(name: String): String = \"Hello, $name!\"\n",
            ),
        ],
        tests: &[(
            "src/test/kotlin/{{snake}}/GreeterTest.kt",
            "package {{snake}}\n\nimport kotlin.test.Test\nimport kotlin.test.assertEquals\n\nclass GreeterTest {\n    @Test\n    fun greetsByName() = assertEquals(\"Hello, Ada!\", greeting(\"Ada\"))\n}\n",
        )],
        run: Some("gradle build"),
        test_run: Some("gradle test"),
        gitignore: ".gradle/\nbuild/\n.kotlin/\n",
        main: "src/main/kotlin/{{snake}}/Greeter.kt",
    },
    Starter {
        title: "Groovy Script",
        subtitle: "Groovy 4 · no build tool",
        language: "Groovy",
        build: "None",
        default_name: "groovy-script",
        files: &[(
            "main.groovy",
            "def greeting(String name) { \"Hello, ${name}!\" }\n\nprintln greeting('{{name}}')\n\n[1, 2, 3].collect { it * it }.each { println \"square: $it\" }\n",
        )],
        tests: &[],
        run: Some("groovy main.groovy"),
        test_run: None,
        gitignore: "",
        main: "main.groovy",
    },
];
