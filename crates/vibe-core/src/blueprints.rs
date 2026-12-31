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
            stack: "TypeScript · React · Tailwind · Zustand",
            description: "Frontend app with Vite, Tailwind 4, Lucide icons and a Zustand store.",
        },
        ProjectBlueprint {
            id: "nextjs-fullstack",
            name: "Next.js Fullstack App",
            stack: "TypeScript · Next.js · Tailwind · App Router",
            description: "Web app with an API route, Tailwind and strict TypeScript.",
        },
        ProjectBlueprint {
            id: "fastapi-python",
            name: "Python FastAPI Service",
            stack: "Python 3 · FastAPI · Uvicorn",
            description: "Web API in Python, with its own documentation page.",
        },
        ProjectBlueprint {
            id: "java-spring",
            name: "Java 21 + Maven API",
            stack: "OpenJDK 21 · Maven · JDK web server",
            description: "Small web API that needs nothing but the JDK.",
        },
        ProjectBlueprint {
            id: "rust-cli",
            name: "Rust CLI / Tool",
            stack: "Rust · Cargo · Clap · Anyhow",
            description: "Command-line program with arguments and error handling.",
        },
    ]
}

/// Scaffolds a starter project inside `~/Projects/<project_name>`, initializes Git, and returns its path.
pub fn scaffold_blueprint(blueprint_id: &str, project_name: &str) -> Result<PathBuf> {
    let files = starter_files(blueprint_id)
        .with_context(|| format!("There is no blueprint called {blueprint_id}"))?;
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
    // An existing project is never written into: the starter files would replace its own
    let projects = home.join("Projects");
    let (final_name, project_dir) = free_project_dir(&projects, &final_name);
    fs::create_dir_all(&project_dir)
        .with_context(|| format!("Failed to create {}", project_dir.display()))?;

    write_starter(&project_dir, &final_name, files)?;

    // Initialize a clean Git repo so VibeOS rewind/undo works from commit 1
    let _ = Command::new("git").args(["init"]).current_dir(&project_dir).status();

    Ok(project_dir)
}

fn free_project_dir(projects: &Path, name: &str) -> (String, PathBuf) {
    let is_free = |p: &Path| match fs::read_dir(p) {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => !p.exists(),
    };
    let mut candidate = name.to_string();
    let mut n = 2;
    while !is_free(&projects.join(&candidate)) {
        candidate = format!("{name}-{n}");
        n += 1;
    }
    let dir = projects.join(&candidate);
    (candidate, dir)
}

/// A starter file: its path in the project, and its text. `__NAME__` is the project's name,
/// `__PACKAGE__` the same in the form that npm, Maven and Cargo accept.
type StarterFile = (&'static str, &'static str);

macro_rules! starter {
    ($id:literal: $($target:literal <- $source:literal),+ $(,)?) => {
        &[$(($target, include_str!(concat!("../blueprints/", $id, "/", $source)))),+]
    };
}

fn starter_files(blueprint_id: &str) -> Option<&'static [StarterFile]> {
    Some(match blueprint_id {
        "react-tailwind" => starter!("react-tailwind":
            "README.md" <- "README.md",
            ".gitignore" <- "gitignore",
            "index.html" <- "index.html",
            "package.json" <- "package.json",
            "src/App.tsx" <- "src/App.tsx",
            "src/index.css" <- "src/index.css",
            "src/main.tsx" <- "src/main.tsx",
            "tsconfig.json" <- "tsconfig.json",
            "vite.config.ts" <- "vite.config.ts",
        ),
        "nextjs-fullstack" => starter!("nextjs-fullstack":
            "README.md" <- "README.md",
            "app/api/hello/route.ts" <- "app/api/hello/route.ts",
            "app/globals.css" <- "app/globals.css",
            "app/layout.tsx" <- "app/layout.tsx",
            "app/page.tsx" <- "app/page.tsx",
            ".gitignore" <- "gitignore",
            "next.config.ts" <- "next.config.ts",
            "package.json" <- "package.json",
            "postcss.config.mjs" <- "postcss.config.mjs",
            "tsconfig.json" <- "tsconfig.json",
        ),
        "fastapi-python" => starter!("fastapi-python":
            "README.md" <- "README.md",
            ".gitignore" <- "gitignore",
            "main.py" <- "main.py",
            "requirements.txt" <- "requirements.txt",
        ),
        "java-spring" => starter!("java-spring":
            "README.md" <- "README.md",
            ".gitignore" <- "gitignore",
            "pom.xml" <- "pom.xml",
            "src/main/java/dev/vetra/App.java" <- "src/main/java/dev/vetra/App.java",
        ),
        "rust-cli" => starter!("rust-cli":
            "Cargo.toml" <- "Cargo.toml.in",
            "README.md" <- "README.md",
            ".gitignore" <- "gitignore",
            "rust-toolchain.toml" <- "rust-toolchain.toml.in",
            "src/main.rs" <- "src/main.rs",
        ),
        _ => return None,
    })
}

/// npm wants lowercase, Cargo no digit in front.
fn package_name(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let trimmed = lower.trim_matches(['-', '_']);
    if trimmed.starts_with(|c: char| c.is_ascii_lowercase()) {
        trimmed.to_string()
    } else {
        format!("app-{trimmed}").trim_end_matches('-').to_string()
    }
}

fn write_starter(dir: &Path, name: &str, files: &[StarterFile]) -> Result<()> {
    let package = package_name(name);
    for (path, text) in files {
        let target = dir.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, text.replace("__NAME__", name).replace("__PACKAGE__", &package))
            .with_context(|| format!("Failed to write {}", target.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_projects_are_never_overwritten() {
        let root = std::env::temp_dir().join(format!("vetra-bp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("app")).unwrap();
        assert_eq!(free_project_dir(&root, "app").0, "app"); // empty folder: fine
        fs::write(root.join("app/main.py"), "mine").unwrap();
        assert_eq!(free_project_dir(&root, "app").0, "app-2");
        fs::write(root.join("app-2"), "a file").unwrap();
        assert_eq!(free_project_dir(&root, "app").0, "app-3");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn package_names_suit_every_tool() {
        assert_eq!(package_name("My-App"), "my-app");
        assert_eq!(package_name("3d-viewer"), "app-3d-viewer");
        assert_eq!(package_name("--"), "app");
    }

    /// Also checks that no file in the folder was forgotten in `starter_files`.
    #[test]
    fn every_blueprint_is_complete() {
        fn count(dir: &Path) -> usize {
            fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .map(|p| if p.is_dir() { count(&p) } else { 1 })
                .sum()
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("blueprints");
        let out = std::env::temp_dir().join(format!("vetra-bp-all-{}", std::process::id()));
        for bp in builtin_blueprints() {
            let files = starter_files(bp.id).unwrap();
            assert_eq!(files.len(), count(&source.join(bp.id)), "{}", bp.id);
            let dir = out.join(bp.id);
            write_starter(&dir, "My-App", files).unwrap();
            for (path, _) in files {
                let text = fs::read_to_string(dir.join(path)).unwrap();
                assert!(!text.contains("__NAME__") && !text.contains("__PACKAGE__"), "{path}");
            }
            assert!(dir.join("README.md").is_file() && dir.join(".gitignore").is_file());
        }
        let _ = fs::remove_dir_all(&out);
        assert!(starter_files("unknown").is_none());
    }

    /// For `tests/blueprints.sh`: writes all starters into the folder in VETRA_BLUEPRINT_OUT.
    #[test]
    #[ignore]
    fn write_all_for_build_test() {
        let out = PathBuf::from(std::env::var_os("VETRA_BLUEPRINT_OUT").unwrap());
        for bp in builtin_blueprints() {
            write_starter(&out.join(bp.id), "My-App", starter_files(bp.id).unwrap()).unwrap();
        }
    }
}
