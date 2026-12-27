package com.portfolioos.android.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

object PortfolioColors {
    val OledBlack = Color(0xFF000000)
    val SurfaceDark = Color(0xFF0D1117)
    val SurfaceElevated = Color(0xFF161B22)
    val HairlineBorder = Color(0xFF21262D)
    val TextPrimary = Color(0xFFE6EDF3)
    val TextSecondary = Color(0xFF8B949E)
    val TextMuted = Color(0xFF6E7681)

    // Calm Hyouka / Noctalia slate-teal & sage accents
    val SlateTeal = Color(0xFF56B6C2)
    val SageAccent = Color(0xFF6BA394)
    val SoftBlue = Color(0xFF58A6FF)

    // Semantic status colors
    val EmeraldNominal = Color(0xFF3FB950)
    val WarmAmber = Color(0xFFD29922)
    val MutedCrimson = Color(0xFFF85149)
}

private val OledDarkColorScheme = darkColorScheme(
    primary = PortfolioColors.SlateTeal,
    onPrimary = PortfolioColors.OledBlack,
    primaryContainer = PortfolioColors.SurfaceElevated,
    onPrimaryContainer = PortfolioColors.TextPrimary,
    secondary = PortfolioColors.SageAccent,
    onSecondary = PortfolioColors.OledBlack,
    background = PortfolioColors.OledBlack,
    onBackground = PortfolioColors.TextPrimary,
    surface = PortfolioColors.SurfaceDark,
    onSurface = PortfolioColors.TextPrimary,
    surfaceVariant = PortfolioColors.SurfaceElevated,
    onSurfaceVariant = PortfolioColors.TextSecondary,
    outline = PortfolioColors.HairlineBorder,
    error = PortfolioColors.MutedCrimson,
    onError = PortfolioColors.OledBlack
)

val PortfolioTypography = Typography(
    displaySmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 32.sp,
        lineHeight = 38.sp,
        letterSpacing = (-0.5).sp,
        fontFeatureSettings = "tnum"
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 22.sp,
        lineHeight = 28.sp,
        fontFeatureSettings = "tnum"
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 16.sp,
        lineHeight = 22.sp,
        fontFeatureSettings = "tnum"
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp,
        fontFeatureSettings = "tnum"
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        fontFeatureSettings = "tnum"
    ),
    labelSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        lineHeight = 14.sp,
        fontFeatureSettings = "tnum"
    )
)

@Composable
fun PortfolioOsTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = OledDarkColorScheme,
        typography = PortfolioTypography,
        content = content
    )
}
