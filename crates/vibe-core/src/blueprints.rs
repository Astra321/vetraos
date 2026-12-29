use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct ProjectBlueprint {
    pub id: &'static str,
    pub name: &'static str,
    pub stack: &'static str,
    pub description: &'static str,
}

pub fn builtin_blueprints() -> Vec<ProjectBlueprint> {
    vec![
        ProjectBlueprint {
            id: "react-tailwind",
            name: "React 19 + Tailwind + Vite",
            stack: "TypeScript · React · Tailwind · Framer Motion",
            description: "Instant frontend app pre-wired with React 19, Vite, Tailwind v4, Lucide & Zustand.",
        },
        ProjectBlueprint {
            id: "nextjs-fullstack",
            name: "Next.js Fullstack App",
            stack: "TypeScript · Next.js · Tailwind · App Router",
            description: "Fullstack web app scaffold with API routes and TypeScript strict mode.",
        },
        ProjectBlueprint {
            id: "fastapi-python",
            name: "Python FastAPI Service",
            stack: "Python 3 · uv · FastAPI · Uvicorn",
            description: "Ultra-fast async Python API ready for AI backends, MCP servers, and React frontends.",
        },
        ProjectBlueprint {
            id: "java-spring",
            name: "Java 21 + Maven API",
            stack: "OpenJDK 21 · Maven · REST Starter",
            description: "Clean Java 21 project with Maven build config ready for VS Code Java Pack.",
        },
        ProjectBlueprint {
            id: "rust-cli",
            name: "Rust CLI / Tool",
            stack: "Rust · Cargo · Clap · Anyhow",
            description: "Zero-overhead native Rust binary starter.",
        },
    ]
}

/// Scaffolds a starter project inside `~/Projects/<project_name>`, initializes Git, and returns its path.
pub fn scaffold_blueprint(blueprint_id: &str, project_name: &str) -> Result<PathBuf> {
    let clean_name: String = project_name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let final_name = if clean_name.is_empty() {
        format!("{blueprint_id}-app")
    } else {
        clean_name
    };

    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/root"));
    let project_dir = home.join("Projects").join(&final_name);
    fs::create_dir_all(&project_dir)
        .with_context(|| format!("Failed to create {}", project_dir.display()))?;

    match blueprint_id {
        "react-tailwind" => write_react_starter(&project_dir, &final_name)?,
        "nextjs-fullstack" => write_nextjs_starter(&project_dir, &final_name)?,
        "fastapi-python" => write_fastapi_starter(&project_dir, &final_name)?,
        "java-spring" => write_java_starter(&project_dir, &final_name)?,
        "rust-cli" => write_rust_starter(&project_dir, &final_name)?,
        _ => write_react_starter(&project_dir, &final_name)?,
    }

    // Initialize a clean Git repo so VibeOS rewind/undo works from commit 1
    let _ = Command::new("git").args(["init"]).current_dir(&project_dir).status();

    Ok(project_dir)
}

fn write_react_starter(dir: &Path, name: &str) -> Result<()> {
    fs::create_dir_all(dir.join("src"))?;
    fs::write(
        dir.join("package.json"),
        format!(
            "{{\n  \"name\": \"{name}\",\n  \"private\": true,\n  \"version\": \"0.1.0\",\n  \"type\": \"module\",\n  \"scripts\": {{\n    \"dev\": \"vite\",\n    \"build\": \"tsc -b && vite build\"\n  }},\n  \"dependencies\": {{\n    \"react\": \"^19.0.0\",\n    \"react-dom\": \"^19.0.0\",\n    \"lucide-react\": \"^0.475.0\",\n    \"zustand\": \"^5.0.0\"\n  }},\n  \"devDependencies\": {{\n    \"@tailwindcss/vite\": \"^4.0.0\",\n    \"tailwindcss\": \"^4.0.0\",\n    \"typescript\": \"^5.7.3\",\n    \"vite\": \"^6.1.0\"\n  }}\n}}\n"
        ),
    )?;
    fs::write(
        dir.join("index.html"),
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"UTF-8\" /><title>{name}</title></head>\n<body class=\"bg-slate-950 text-white\"><div id=\"root\"></div><script type=\"module\" src=\"/src/main.tsx\"></script></body>\n</html>\n"
        ),
    )?;
    fs::write(
        dir.join("src/main.tsx"),
        "import React from 'react';\nimport ReactDOM from 'react-dom/client';\n\nfunction App() {\n  return (\n    <main className=\"min-h-screen flex items-center justify-center\">\n      <h1 className=\"text-4xl font-bold\">Built on VibeOS</h1>\n    </main>\n  );\n}\n\nReactDOM.createRoot(document.getElementById('root')!).render(<App />);\n",
    )?;
    Ok(())
}

fn write_nextjs_starter(dir: &Path, name: &str) -> Result<()> {
    fs::create_dir_all(dir.join("app"))?;
    fs::write(
        dir.join("package.json"),
        format!(
            "{{\n  \"name\": \"{name}\",\n  \"version\": \"0.1.0\",\n  \"private\": true,\n  \"scripts\": {{\n    \"dev\": \"next dev --turbopack\",\n    \"build\": \"next build\",\n    \"start\": \"next start\"\n  }},\n  \"dependencies\": {{\n    \"next\": \"^15.2.0\",\n    \"react\": \"^19.0.0\",\n    \"react-dom\": \"^19.0.0\"\n  }},\n  \"devDependencies\": {{\n    \"typescript\": \"^5.7.3\",\n    \"tailwindcss\": \"^4.0.0\"\n  }}\n}}\n"
        ),
    )?;
    fs::write(
        dir.join("app/page.tsx"),
        "export default function Home() {\n  return <main style={{ padding: 48 }}><h1>Next.js on VibeOS</h1></main>;\n}\n",
    )?;
    Ok(())
}

fn write_fastapi_starter(dir: &Path, name: &str) -> Result<()> {
    fs::write(
        dir.join("pyproject.toml"),
        format!(
            "[project]\nname = \"{name}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.11\"\ndependencies = [\"fastapi>=0.115\", \"uvicorn[standard]>=0.34\"]\n"
        ),
    )?;
    fs::write(
        dir.join("main.py"),
        "from fastapi import FastAPI\n\napp = FastAPI(title=\"VibeOS API\")\n\n@app.get(\"/\")\ndef root():\n    return {\"status\": \"vibing\", \"os\": \"VibeOS\"}\n",
    )?;
    Ok(())
}

fn write_java_starter(dir: &Path, name: &str) -> Result<()> {
    fs::create_dir_all(dir.join("src/main/java/dev/vibeos"))?;
    fs::write(
        dir.join("pom.xml"),
        format!(
            "<project xmlns=\"http://maven.apache.org/POM/4.0.0\">\n  <modelVersion>4.0.0</modelVersion>\n  <groupId>dev.vibeos</groupId>\n  <artifactId>{name}</artifactId>\n  <version>0.1.0</version>\n  <properties>\n    <maven.compiler.release>21</maven.compiler.release>\n  </properties>\n</project>\n"
        ),
    )?;
    fs::write(
        dir.join("src/main/java/dev/vibeos/App.java"),
        "package dev.vibeos;\n\npublic class App {\n    public static void main(String[] args) {\n        System.out.println(\"Hello from Java 21 on VibeOS!\");\n    }\n}\n",
    )?;
    Ok(())
}

fn write_rust_starter(dir: &Path, name: &str) -> Result<()> {
    fs::create_dir_all(dir.join("src"))?;
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nanyhow = \"1.0\"\nclap = {{ version = \"4.5\", features = [\"derive\"] }}\n"
        ),
    )?;
    fs::write(
        dir.join("src/main.rs"),
        "fn main() {\n    println!(\"Built with Rust on VibeOS!\");\n}\n",
    )?;
    Ok(())
}
