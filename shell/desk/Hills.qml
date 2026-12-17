import QtQuick
import qs.theme

// Hills in layers at dusk, or by day in the light theme.
Canvas {
    readonly property var palette: [Theme.sky, Theme.hills, Theme.sun]

    onPaletteChanged: requestPaint()

    onPaint: {
        const context = getContext("2d");
        const sky = context.createLinearGradient(0, 0, 0, height);
        [0, 0.34, 0.6, 0.75].forEach((stop, i) => sky.addColorStop(stop, Theme.sky[i]));
        context.fillStyle = sky;
        context.fillRect(0, 0, width, height);

        context.fillStyle = Theme.sun;
        context.beginPath();
        context.arc(width * 0.664, height * 0.485, height * 0.0575, 0, Math.PI * 2);
        context.fill();

        // The same seed always, so the hills never move.
        let seed = 29;
        const random = () => (seed = seed * 16807 % 2147483647) / 2147483647;

        Theme.hills.forEach((color, i) => {
            const base = 0.5 + i * 0.0725;
            const rise = 0.0775 - i * 0.00375;
            const [a, b, c, d] = [0, 1, 2, 3].map(() => random() * 9);
            const ridge = t => base - rise * (Math.sin(t * (4 + i * 0.7) + a) * 0.6 + Math.sin(t * (11 + i) + b) * 0.3 + Math.sin(t * 29 + c) * 0.09 + Math.sin(t * 67 + d) * 0.03);

            const fill = context.createLinearGradient(0, (base - rise) * height, 0, height);
            fill.addColorStop(0, color);
            fill.addColorStop(1, Theme.hills[Math.max(0, i - 1)]);
            context.fillStyle = fill;
            context.beginPath();
            context.moveTo(0, height);
            for (let x = 0; x <= width + 4; x += 4)
                context.lineTo(x, ridge(x / width) * height);
            context.lineTo(width, height);
            context.fill();
        });
    }
}
