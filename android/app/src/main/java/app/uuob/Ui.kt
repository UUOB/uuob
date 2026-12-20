package app.uuob

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

// UUOB's own controls, the same as when its screens were a web page
// (ui/tokens.css): pill buttons, grouped rows, the green switch, centred
// sheets and its line icons. Sizes and colours are taken from there.

/** The kit's tokens (sdk/kit/android Theme.kt), under the names UUOB's screens use, plus a few of UUOB's own. */
object Look {
  val dark @Composable get() = MaterialTheme.colorScheme.background.luminance() < 0.5f
  /** `--bg-elevated`: sheets, the chosen segment, toasts. */
  val elevated @Composable get() = MaterialTheme.colorScheme.surface
  /** `--line`. */
  val line @Composable get() = app.uuob.kit.Tokens.line
  /** `--text-2`, `--text-3`. */
  val text2 @Composable get() = app.uuob.kit.Tokens.text2
  val text3 @Composable get() = app.uuob.kit.Tokens.text3
  /** `--hover`, `--active`: the tab bar's tiles. */
  val active @Composable get() = if (dark) Color.White.copy(alpha = 0.1f) else Color.Black.copy(alpha = 0.08f)
  val accentSoft @Composable get() = app.uuob.kit.Tokens.accentSoft
  val dangerSoft @Composable get() = MaterialTheme.colorScheme.error.copy(alpha = if (dark) 0.14f else 0.1f)
}

// ---------- icons ----------

/** UUOB's own line icons, beyond the kit's (24 point grid, 1.75 stroke): the QR scanner, an arrow. */
private val paths = mapOf(
  "right" to "M5 12h14M13 6l6 6-6 6",
  "scan" to "M4 8V5a1 1 0 0 1 1-1h3M16 4h3a1 1 0 0 1 1 1v3M20 16v3a1 1 0 0 1-1 1h-3M8 20H5a1 1 0 0 1-1-1v-3M7 12h10",
)

private val vectors = HashMap<String, ImageVector>()

private fun vector(name: String, stroke: Float): ImageVector = vectors.getOrPut("$name/$stroke") {
  ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
    addPath(
      PathParser().parsePathString(paths[name] ?: "").toNodes(),
      stroke = SolidColor(Color.Black), strokeLineWidth = stroke, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round,
    )
  }.build()
}

/** A line icon: one of UUOB's own ([paths]), or the kit's. */
@Composable
fun Ico(name: String, contentDescription: String? = null, modifier: Modifier = Modifier, tint: Color = LocalContentColor.current, size: Dp = 22.dp, stroke: Float = 1.75f) {
  val m = if (contentDescription != null) modifier.semantics { this.contentDescription = contentDescription } else modifier
  if (name in paths) androidx.compose.material3.Icon(rememberVectorPainter(vector(name, stroke)), contentDescription, modifier.size(size), tint = tint)
  else app.uuob.kit.Icon24(name, m, size, stroke, tint)
}

// ---------- buttons ----------

// The kit's buttons (`.btn`: pills 40 high, 50 `large`), under the names Material's buttons had in these screens.
@Composable fun UButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, large: Boolean = false, content: @Composable RowScope.() -> Unit) =
  app.uuob.kit.Btn(onClick, modifier, app.uuob.kit.BtnKind.Primary, large, enabled, content = content)
@Composable fun UTonal(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, large: Boolean = false, content: @Composable RowScope.() -> Unit) =
  app.uuob.kit.Btn(onClick, modifier, app.uuob.kit.BtnKind.Normal, large, enabled, content = content)
@Composable fun UGhost(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, large: Boolean = false, content: @Composable RowScope.() -> Unit) =
  app.uuob.kit.Btn(onClick, modifier, app.uuob.kit.BtnKind.Ghost, large, enabled, content = content)
@Composable fun UDanger(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, large: Boolean = false, content: @Composable RowScope.() -> Unit) =
  app.uuob.kit.Btn(onClick, modifier, app.uuob.kit.BtnKind.Danger, large, enabled, content = content)

// ---------- rows ----------

/**
 * `.row` in a `.group`: 18 of room at the sides, a semibold line with a grey caption under it.
 * Without a leading tile: 14 above and below, at least 56 high. With one (a 36 tile, avatar or
 * dot): the tile 18 from the left, top and bottom, so a one- or two-line row is 72 high with its
 * text centred; text taller than that starts 18 from the top, the tile top-aligned beside it.
 * `inset`: the side room (0 in a sheet, whose own 20 is the edge). (The other parameters are
 * Material's ListItem's, so the screens read as before; `colors` is not used.)
 */
/** A row's trailing ›, its glyph (not its 22 box) on the row's end, like an icon button's. */
@Composable
fun RowChevron() = Ico("chevron", null, Modifier.offset(x = app.uuob.kit.inkShift("chevron", 22.dp, 22.dp, app.uuob.kit.Edge.End)))

@Composable
fun Item(
  headlineContent: @Composable () -> Unit,
  modifier: Modifier = Modifier,
  supportingContent: (@Composable () -> Unit)? = null,
  leadingContent: (@Composable () -> Unit)? = null,
  trailingContent: (@Composable () -> Unit)? = null,
  @Suppress("UNUSED_PARAMETER") colors: Any? = null,
  inset: Dp = 18.dp,
) {
  val text: @Composable () -> Unit = {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
      ProvideTextStyle(MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.SemiBold)) { headlineContent() }
      if (supportingContent != null) {
        CompositionLocalProvider(LocalContentColor provides Look.text2) {
          ProvideTextStyle(MaterialTheme.typography.bodySmall.copy(color = Look.text2)) { supportingContent() }
        }
      }
    }
  }
  val trailing: @Composable () -> Unit = { if (trailingContent != null) CompositionLocalProvider(LocalContentColor provides Look.text2) { trailingContent() } }
  if (leadingContent == null) {
    Row(
      modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = inset, vertical = 14.dp),
      horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
      Box(Modifier.weight(1f)) { text() }
      trailing()
    }
    return
  }
  androidx.compose.ui.layout.Layout(
    content = { Box { leadingContent() }; text(); Box { trailing() } },
    modifier = modifier.fillMaxWidth().padding(horizontal = inset),
  ) { ms, c ->
    val pad = 18.dp.roundToPx(); val gap = 14.dp.roundToPx(); val row = 72.dp.roundToPx()
    val free = androidx.compose.ui.unit.Constraints()
    val lead = ms[0].measure(free)
    val trail = ms[2].measure(free)
    val textW = (c.maxWidth - lead.width - gap - if (trail.width > 0) trail.width + gap else 0).coerceAtLeast(0)
    val body = ms[1].measure(androidx.compose.ui.unit.Constraints(minWidth = textW, maxWidth = textW))
    // Two lines (a name and a caption) still fit a 72 row; more and the row grows, top-aligned.
    val tall = body.height > row - 2 * 12.dp.roundToPx()
    val h = if (tall) body.height + 2 * pad else maxOf(row, lead.height + 2 * pad)
    layout(c.maxWidth, h) {
      val leadY = if (tall) pad else (h - lead.height) / 2
      lead.place(0, leadY)
      body.place(lead.width + gap, if (tall) pad else (h - body.height) / 2)
      trail.place(c.maxWidth - trail.width, leadY + (lead.height - trail.height) / 2)
    }
  }
}

/** The hairline between two rows. */
@Composable
fun Line(modifier: Modifier = Modifier) = Box(modifier.fillMaxWidth().height(1.dp).background(Look.line))

// ---------- switch ----------

/** `.switch`: the kit's, 51 by 31, green when on. */
@Composable
fun Toggle(checked: Boolean, onChange: (Boolean) -> Unit) = app.uuob.kit.WebSwitch(checked, onChange, Modifier.semantics { contentDescription = if (checked) "On" else "Off" })

// ---------- sheets ----------

/**
 * `.sheet`: a card in the middle of the screen over a dimmed one, 26 point
 * corners. Tapping outside or back closes it (`onDismissRequest`). (The other
 * parameters are the ones Material's bottom sheet took here; they are not used.)
 */
@Composable
fun Sheet(
  onDismissRequest: () -> Unit,
  @Suppress("UNUSED_PARAMETER") sheetState: Any? = null,
  @Suppress("UNUSED_PARAMETER") dragHandle: Any? = null,
  content: @Composable ColumnScope.() -> Unit,
) = app.uuob.kit.WebSheet(onDismissRequest, padding = 0.dp) {
  ProvideTextStyle(MaterialTheme.typography.bodyLarge) { content() }
}

/** A grey lead line, as under a page's or a sheet's title. */
@Composable
fun Secondary(text: String, modifier: Modifier = Modifier, center: Boolean = false) =
  Text(text, modifier, style = MaterialTheme.typography.bodyLarge, color = Look.text2, textAlign = if (center) androidx.compose.ui.text.style.TextAlign.Center else null)

/** `.tag`: "This device", small and blue in a pill. */
@Composable
fun Tag(text: String) =
  Text(
    text, Modifier.padding(start = 6.dp).clip(CircleShape).background(Look.accentSoft).padding(horizontal = 8.dp, vertical = 2.dp),
    style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.SemiBold), color = app.uuob.kit.Tokens.accentText,
  )

/** A border for cards: `--line`. */
val cardEdge @Composable get() = BorderStroke(1.dp, Look.line)
