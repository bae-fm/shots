//! That the text of what a picture is of is drawn with the fonts the page loaded
//! itself. A character that none of them has would be drawn with another font,
//! a placeholder where the machine has the last resort font alone
//! (chrome/given.rs): it is an error that a person fixes in the design system.

use crate::render::chrome::DrawPage;
use chromiumoxide::cdp::browser_protocol::css::{
    self, GetPlatformFontsForNodeParams, PlatformFontUsage,
};
use chromiumoxide::cdp::browser_protocol::dom::{
    self, BackendNodeId, GetDocumentParams, Node, NodeId, QuerySelectorParams, ResolveNodeParams,
};
use chromiumoxide::cdp::js_protocol::runtime::{CallArgument, CallFunctionOnParams};
use std::collections::BTreeSet;

/// The attribute of the span that a character is drawn in by itself.
const PROBE: &str = "data-shots-probe";

/// Draws one character in a span of its own, in the font of the element it is
/// called on, or of the element's pseudo-element <pseudo>.
const DRAW_ALONE: &str = "function(pseudo, character, probe) {
  const style = getComputedStyle(this, pseudo);
  const span = document.createElement('span');
  span.setAttribute(probe, '');
  for (const property of ['fontFamily', 'fontSize', 'fontStretch', 'fontStyle', 'fontVariant', 'fontWeight', 'textTransform']) {
    span.style[property] = style[property];
  }
  span.textContent = character;
  document.body.append(span);
  // Chrome reports no font for text it has not laid out.
  span.getBoundingClientRect();
}";

/// The text that the pseudo-element <pseudo> of the element it is called on
/// writes, without the quotes CSS gives it.
const CONTENT: &str = "function(pseudo) {
  const content = getComputedStyle(this, pseudo).content;
  return content.startsWith('\"') ? content.slice(1, -1) : content;
}";

/// Removes the span that `DRAW_ALONE` added.
const REMOVE_PROBE: &str = "document.querySelector('[data-shots-probe]').remove()";

/// What on a page draws text: a text node, or a pseudo-element.
struct Writer {
    /// The node whose fonts Chrome is asked for.
    node: NodeId,
    /// The element whose style the text has: the text node's parent, or the
    /// element the pseudo-element is of.
    element: NodeId,
    /// The pseudo-element, as CSS names it.
    pseudo: Option<String>,
    /// The text node's text; empty for a pseudo-element, whose text its style
    /// has.
    text: String,
}

/// Every writer of <node> and of what is below it, into <writers>.
fn writers(node: &Node, into: &mut Vec<Writer>) {
    // A document's head and its scripts and styles draw nothing.
    if ["head", "script", "style", "template"].contains(&node.local_name.as_str()) {
        return;
    }
    for pseudo in node.pseudo_elements.iter().flatten() {
        let kind = pseudo
            .pseudo_type
            .as_ref()
            .expect("Chrome gives a pseudo-element its type");
        into.push(Writer {
            node: pseudo.node_id,
            element: node.node_id,
            pseudo: Some(format!("::{}", kind.as_ref())),
            text: String::new(),
        });
    }
    for child in node.children.iter().flatten() {
        // A text node (`Node.TEXT_NODE`).
        if child.node_type != 3 {
            writers(child, into);
        } else if !child.node_value.trim().is_empty() {
            into.push(Writer {
                node: child.node_id,
                element: node.node_id,
                pseudo: None,
                text: child.node_value.trim().to_string(),
            });
        }
    }
    for below in node
        .shadow_roots
        .iter()
        .flatten()
        .chain(node.content_document.as_deref())
    {
        writers(below, into);
    }
}

/// The fonts Chrome drew the text of <node> with that the page did not load.
async fn others(page: &DrawPage, node: NodeId) -> Result<Vec<PlatformFontUsage>, String> {
    let fonts = page
        .run(GetPlatformFontsForNodeParams::new(node))
        .await
        .map_err(|e| e.to_string())?;
    Ok(fonts
        .result
        .fonts
        .into_iter()
        .filter(|font| !font.is_custom_font)
        .collect())
}

/// Calls <function> on the element <element> with <arguments>, and gives what
/// it returns.
async fn on_element(
    page: &DrawPage,
    element: NodeId,
    function: &str,
    arguments: &[serde_json::Value],
) -> Result<Option<serde_json::Value>, String> {
    let object = page
        .run(ResolveNodeParams::builder().node_id(element).build())
        .await
        .map_err(|e| e.to_string())?
        .result
        .object
        .object_id
        .ok_or("Chrome gave no object for an element")?;
    let call = CallFunctionOnParams::builder()
        .function_declaration(function)
        .object_id(object)
        .arguments(arguments.iter().map(|value| CallArgument {
            value: Some(value.clone()),
            unserializable_value: None,
            object_id: None,
        }))
        .return_by_value(true)
        .build()?;
    let answer = page.run(call).await.map_err(|e| e.to_string())?.result;
    if let Some(thrown) = answer.exception_details {
        return Err(format!("reading a page's fonts failed: {}", thrown.text));
    }
    Ok(answer.result.value)
}

/// The characters of <text> that <writer> draws from a font the page did not
/// load, each drawn alone to tell.
async fn missing(
    page: &DrawPage,
    document: NodeId,
    writer: &Writer,
    text: &str,
) -> Result<Vec<char>, String> {
    let mut missing = Vec::new();
    let characters: BTreeSet<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    for character in characters {
        let arguments = [
            serde_json::json!(writer.pseudo),
            serde_json::json!(character),
            serde_json::json!(PROBE),
        ];
        on_element(page, writer.element, DRAW_ALONE, &arguments).await?;
        let probe = page
            .run(QuerySelectorParams::new(document, format!("[{PROBE}]")))
            .await
            .map_err(|e| e.to_string())?
            .result
            .node_id;
        if !others(page, probe).await?.is_empty() {
            missing.push(character);
        }
        page.evaluate(REMOVE_PROBE)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(missing)
}

/// What says that <writer> drew <text> with <fonts>, of which <missing> are the
/// characters.
fn fault(writer: &Writer, text: &str, missing: &[char], fonts: &[PlatformFontUsage]) -> String {
    let what = match &writer.pseudo {
        Some(pseudo) => format!("the {pseudo} text {text:?}"),
        None => format!("the text {text:?}"),
    };
    let characters = missing
        .iter()
        .map(|c| format!("'{c}' (U+{:04X})", u32::from(*c)))
        .collect::<Vec<_>>()
        .join(", ");
    let families = fonts
        .iter()
        .map(|font| font.family_name.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(", ");
    if characters.is_empty() {
        format!("{what} draws from {families}, a font the page did not load")
    } else {
        format!(
            "{what} draws {characters} from {families}, a font the page did not load: add a face \
             with it to the design system"
        )
    }
}

/// The node of <node> and what is below it that Chrome knows as <id>.
fn find(node: &Node, id: BackendNodeId) -> Option<&Node> {
    if node.backend_node_id == id {
        return Some(node);
    }
    node.children
        .iter()
        .flatten()
        .chain(node.shadow_roots.iter().flatten())
        .chain(node.content_document.as_deref())
        .find_map(|below| find(below, id))
}

/// Fails, naming each text and character, when <page> drew a glyph of <of>,
/// the element its picture is of, or of the whole page without one, from a
/// font that it did not load itself. Changes the page as it looks for the
/// character, so the page's picture is taken before.
pub(crate) async fn check(page: &DrawPage, of: Option<BackendNodeId>) -> Result<(), String> {
    page.run(dom::EnableParams::default())
        .await
        .map_err(|e| e.to_string())?;
    page.run(css::EnableParams::default())
        .await
        .map_err(|e| e.to_string())?;
    let document = page
        .run(GetDocumentParams::builder().depth(-1).pierce(true).build())
        .await
        .map_err(|e| e.to_string())?
        .result
        .root;
    let pictured = match of {
        Some(id) => find(&document, id).ok_or("the page lost the element its picture is of")?,
        None => &document,
    };
    let mut found = Vec::new();
    writers(pictured, &mut found);
    let mut faults = Vec::new();
    for writer in &found {
        let fonts = others(page, writer.node).await?;
        if fonts.is_empty() {
            continue;
        }
        let text = match &writer.pseudo {
            Some(pseudo) => {
                let content =
                    on_element(page, writer.element, CONTENT, &[pseudo.as_str().into()]).await?;
                content
                    .as_ref()
                    .and_then(|content| content.as_str())
                    .ok_or_else(|| format!("Chrome gave no content for a {pseudo}"))?
                    .to_string()
            }
            None => writer.text.clone(),
        };
        let missing = missing(page, document.node_id, writer, &text).await?;
        faults.push(fault(writer, &text, &missing, &fonts));
    }
    if faults.is_empty() {
        return Ok(());
    }
    Err(faults.join("; "))
}

#[cfg(test)]
#[path = "own_fonts_tests.rs"]
mod tests;
