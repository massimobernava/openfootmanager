//! The self-contained page recorded scenes are watched in.

use serde::Serialize;

use crate::record::Recording;

/// Scenes shown together under one button.
#[derive(Serialize)]
pub struct Example {
    /// Key of its name in the viewer's texts, and of what it is about with `About` after it.
    pub title: &'static str,
    /// What the texts cannot know, such as which match it is; shown before what it is about.
    pub note: String,
    /// The two clubs of a match, the home side first. Each keeps its colour and its half of the pitch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clubs: Option<[String; 2]>,
    pub scenes: Vec<Recording>,
}

/// The page, with its scenes inside it.
pub fn html(examples: &[Example]) -> Result<String, serde_json::Error> {
    let examples = serde_json::to_string(examples)?;
    // A name with `</script>` in it would close the page's own script.
    let levels = serde_json::to_string(&crate::highlight::levels())?;
    Ok(include_str!("viewer.html")
        .replace("/*LEVELS*/[]", &levels)
        .replace("/*EXAMPLES*/[]", &examples.replace("</", "<\\/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Given a match whose name would close the page's script,
    /// When the page is written,
    /// Then it stays inside it.
    #[test]
    fn a_name_cannot_close_the_script() -> Result<(), serde_json::Error> {
        let example = |note: &str| Example {
            title: "counter",
            note: note.to_string(),
            clubs: None,
            scenes: Vec::new(),
        };
        let ends = |page: String| page.matches("</script>").count();
        let plain = ends(html(&[example("United")])?);
        assert_eq!(ends(html(&[example("</script>United")])?), plain);
        Ok(())
    }
}
