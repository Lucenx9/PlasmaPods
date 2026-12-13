.pragma library

function luminance(color) {
    function linear(channel) {
        return channel <= 0.04045 ? channel / 12.92 : Math.pow((channel + 0.055) / 1.055, 2.4)
    }
    return 0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

// Keep the theme's accent when possible. Only adjust small text, not the artwork.
function readable(accent, background, normal) {
    const base = luminance(background) + 0.05
    for (let step = 0; step < 10; ++step) {
        const color = step === 0 ? accent : Qt.tint(accent, Qt.alpha(normal, step / 10))
        const ink = luminance(color) + 0.05
        if (Math.max(ink, base) >= 4.5 * Math.min(ink, base)) return color
    }
    return normal
}
