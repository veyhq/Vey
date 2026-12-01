
const fs = require('fs');

let raw = fs.readFileSync('ui/shared/controls.slint', 'utf8');
const isCrlf = raw.includes('\r\n');
let content = raw.replace(/\r\n/g, '\n');

// 1. Action: add focus ring
const oldActionTouch = `    touch := TouchArea { enabled: root.enabled; mouse-cursor: pointer; clicked => { focus-scope.focus(); root.clicked(); } }
    accessible-role: button;`;
const newActionTouch = `    if focus-scope.has-focus: Rectangle {
        x: 0px; y: 0px; width: 100%; height: 100%;
        border-radius: root.border-radius;
        border-width: 2px;
        border-color: root.primary ? Tokens.brand-ink : Tokens.focus-ring;
        background: transparent;
    }
    touch := TouchArea { enabled: root.enabled; mouse-cursor: pointer; clicked => { focus-scope.focus(); root.clicked(); } }
    accessible-role: button;`;

if (content.includes(oldActionTouch)) {
    content = content.replace(oldActionTouch, newActionTouch);
    console.log('Action focus ring updated');
} else {
    console.log('Action touch target not matched');
}

// 2. NavItem: border-radius, background, left indicator, focus ring
const oldNavItem = `export component NavItem inherits Rectangle {
    in property <string> text;
    in property <image> icon;
    in property <bool> selected;
    in property <bool> collapsed;
    callback clicked();
    height: max(Tokens.metric-control-xl, nav-label.preferred-height + Tokens.space-3);
    border-radius: Tokens.radius-md;
    background: selected ? Tokens.neutral-100 : (touch.has-hover || touch.pressed) ? Tokens.neutral-150 : transparent;
    border-width: 0px;
    border-color: #ffffff14;
    animate background { duration: Motion.feedback; }
    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: root.border-radius; hovered: touch.has-hover; focused: focus-scope.has-focus; pressed: touch.pressed; light-base: false; }
    if root.selected: Rectangle {
        x: 0px; y: (parent.height - self.height) / 2;
        width: 2px; height: 20px; border-radius: 1px; background: Tokens.brand-500;
    }`;

const newNavItem = `export component NavItem inherits Rectangle {
    in property <string> text;
    in property <image> icon;
    in property <bool> selected;
    in property <bool> collapsed;
    callback clicked();
    height: max(Tokens.metric-control-xl, nav-label.preferred-height + Tokens.space-3);
    border-radius: Tokens.radius-lg;
    background: selected ? Tokens.primary-container.with-alpha(0.65) : (touch.has-hover || touch.pressed) ? Tokens.neutral-150 : transparent;
    border-width: 0px;
    border-color: #ffffff14;
    animate background { duration: Motion.feedback; }
    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: root.border-radius; hovered: touch.has-hover; focused: focus-scope.has-focus; pressed: touch.pressed; light-base: false; }
    if root.selected: Rectangle {
        x: 2px; y: (parent.height - 22px) / 2;
        width: 3px; height: 22px; border-radius: 1.5px; background: Tokens.brand-500;
    }
    if focus-scope.has-focus: Rectangle {
        x: 0px; y: 0px; width: 100%; height: 100%;
        border-radius: root.border-radius;
        border-width: 1px;
        border-color: Tokens.focus-ring;
        background: transparent;
    }`;

if (content.includes(oldNavItem)) {
    content = content.replace(oldNavItem, newNavItem);
    console.log('NavItem updated');
} else {
    console.log('NavItem not matched');
}

// 3. Artwork: subtle inner rim
const oldArtImage = `        Image { source: root.art; width: 100%; height: 100%; image-fit: cover; }
    }`;
const newArtImage = `        Image { source: root.art; width: 100%; height: 100%; image-fit: cover; }
        // Subtle inner rim highlight for crisp contrast on dark covers
        Rectangle {
            width: 100%; height: 100%; border-radius: root.border-radius;
            border-width: 1px;
            border-color: #ffffff14;
            background: transparent;
        }
    }`;

if (content.includes(oldArtImage)) {
    content = content.replace(oldArtImage, newArtImage);
    console.log('Artwork rim updated');
} else {
    console.log('Artwork image not matched');
}

// 4. SongRow: active left pill & focus outline
const oldSongGloss = `    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: root.border-radius; hovered: row-touch.has-hover; focused: row-focus.has-focus; pressed: row-touch.pressed; light-base: false; }
    HorizontalLayout {`;
const newSongGloss = `    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: root.border-radius; hovered: row-touch.has-hover; focused: row-focus.has-focus; pressed: row-touch.pressed; light-base: false; }
    if root.current: Rectangle {
        x: 0px; y: (parent.height - 24px) / 2;
        width: 3px; height: 24px; border-radius: 1.5px; background: Tokens.brand-500;
    }
    if row-focus.has-focus: Rectangle {
        x: 0px; y: 0px; width: 100%; height: 100%;
        border-radius: root.border-radius;
        border-width: 1px;
        border-color: Tokens.focus-ring;
        background: transparent;
    }
    HorizontalLayout {`;

if (content.includes(oldSongGloss)) {
    content = content.replace(oldSongGloss, newSongGloss);
    console.log('SongRow updated');
} else {
    console.log('SongRow gloss not matched');
}

// 5. Transport: gradient background, shadow, top light catch, focus ring
const oldTransport = `    background: (touch.has-hover || touch.pressed) ? Tokens.brand-300 : Tokens.brand-500;
    animate background { duration: Motion.feedback; }
    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: root.border-radius; hovered: touch.has-hover; focused: focus-scope.has-focus; pressed: touch.pressed; light-base: true; }`;

const newTransport = `    background: (touch.has-hover || touch.pressed) ? @linear-gradient(180deg, Tokens.brand-300 0%, Tokens.brand-500 100%) : @linear-gradient(180deg, Tokens.brand-500 0%, Tokens.brand-600 100%);
    animate background { duration: Motion.feedback; }
    // Soft ambient elevation shadow behind hero transport
    if !root.brand: Rectangle {
        x: 0px; y: 2px; width: 100%; height: 100%;
        border-radius: root.border-radius;
        background: #00000030;
    }
    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: root.border-radius; hovered: touch.has-hover; focused: focus-scope.has-focus; pressed: touch.pressed; light-base: true; }
    // Top light-catch rim for a precision hardware feel
    Rectangle {
        x: 1px; y: 1px; width: root.width - 2px; height: (root.height - 2px) / 2;
        border-radius: root.border-radius;
        background: @linear-gradient(180deg, #ffffff40 0%, transparent 100%);
    }`;

if (content.includes(oldTransport)) {
    content = content.replace(oldTransport, newTransport);
    console.log('Transport updated');
} else {
    console.log('Transport not matched');
}

// Transport focus scope
const oldTransportFocus = `    focus-scope := FocusScope {`;
const newTransportFocus = `    if focus-scope.has-focus: Rectangle {
        x: -3px; y: -3px; width: root.width + 6px; height: root.height + 6px;
        border-radius: root.border-radius + 3px;
        border-width: 2px;
        border-color: Tokens.focus-ring;
        background: transparent;
    }
    focus-scope := FocusScope {`;

// replace only inside Transport
const transportIdx = content.indexOf('export component Transport');
if (transportIdx !== -1) {
    const afterTransport = content.indexOf(oldTransportFocus, transportIdx);
    if (afterTransport !== -1) {
        content = content.slice(0, afterTransport) + newTransportFocus + content.slice(afterTransport + oldTransportFocus.length);
        console.log('Transport focus ring updated');
    }
}

// 6. SeekBar: interactive rail expansion, glowing thumb, audio gradient
const oldSeekBar = `export component SeekBar inherits Rectangle {
    in property <float> position;
    in property <float> duration;
    in property <bool> accent;
    callback seek(float);
    // Keep a steady 6px rail inside the taller touch target; keyboard focus gets
    // its own outline without a persistent hover/focus fill after pointer seeks.
    height: TouchStyle.mobile ? Tokens.metric-control-xl : Tokens.metric-control-xs;
    private property <float> ratio: root.duration > 0 ? clamp(root.position / root.duration, 0, 1) : 0;
    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: Tokens.radius-xs; hovered: false; focused: false; pressed: touch.pressed; light-base: false; }
    Rectangle {
        y: (root.height - 6px) / 2;
        height: 6px;
        width: 100%;
        border-radius: Tokens.radius-xs;
        background: Tokens.neutral-200;
        Rectangle {
            x: 0px;
            y: 0px;
            width: parent.width * root.ratio;
            height: 100%;
            border-radius: Tokens.radius-xs;
            background: root.accent ? Tokens.brand-500 : Tokens.ink-100;
        }
    }
    Rectangle {
        x: (root.width - self.width) * root.ratio;
        y: (root.height - self.height) / 2;
        width: TouchStyle.mobile ? 14px : 12px;
        height: TouchStyle.mobile ? 14px : 12px;
        border-radius: self.width / 2;
        background: root.accent ? Tokens.brand-300 : Tokens.ink-100;
    }
    if focus-scope.has-focus: Rectangle {
        x: 9px;
        y: (root.height - 16px) / 2;
        width: max(0px, parent.width - 18px);
        height: 16px;
        border-radius: 8px;
        border-width: 1px;
        border-color: Tokens.focus-ring;
        background: transparent;
    }`;

const newSeekBar = `export component SeekBar inherits Rectangle {
    in property <float> position;
    in property <float> duration;
    in property <bool> accent;
    callback seek(float);
    // Responsive scrubber rail with interactive hover feedback
    height: TouchStyle.mobile ? Tokens.metric-control-xl : Tokens.metric-control-xs;
    private property <float> ratio: root.duration > 0 ? clamp(root.position / root.duration, 0, 1) : 0;
    private property <bool> active: touch.has-hover || touch.pressed;
    private property <length> rail-height: root.active ? 6px : 4px;
    private property <length> thumb-size: TouchStyle.mobile ? (root.active ? 18px : 14px) : (root.active ? 16px : 12px);
    animate rail-height { duration: Motion.feedback; easing: ease-out; }
    animate thumb-size { duration: Motion.feedback; easing: ease-out; }
    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: Tokens.radius-xs; hovered: false; focused: false; pressed: touch.pressed; light-base: false; }
    // Background groove
    Rectangle {
        y: (root.height - root.rail-height) / 2;
        height: root.rail-height;
        width: 100%;
        border-radius: root.rail-height / 2;
        background: Tokens.neutral-200;
        // Progress fill with rich audio gradient
        Rectangle {
            x: 0px;
            y: 0px;
            width: parent.width * root.ratio;
            height: 100%;
            border-radius: root.rail-height / 2;
            background: root.accent ? @linear-gradient(90deg, Tokens.brand-600 0%, Tokens.brand-500 70%, Tokens.brand-300 100%) : Tokens.ink-100;
        }
    }
    // Subtle thumb aura glow on hover / active drag
    if root.active: Rectangle {
        x: (root.width - root.thumb-size - 8px) * root.ratio;
        y: (root.height - root.thumb-size - 8px) / 2;
        width: root.thumb-size + 8px;
        height: root.thumb-size + 8px;
        border-radius: self.width / 2;
        background: Tokens.brand-300.with-alpha(0.35);
    }
    // Interactive Thumb
    Rectangle {
        x: (root.width - root.thumb-size) * root.ratio;
        y: (root.height - root.thumb-size) / 2;
        width: root.thumb-size;
        height: root.thumb-size;
        border-radius: root.thumb-size / 2;
        background: root.accent ? Tokens.brand-300 : Tokens.ink-100;
    }
    if focus-scope.has-focus: Rectangle {
        x: 0px;
        y: (root.height - 18px) / 2;
        width: 100%;
        height: 18px;
        border-radius: 9px;
        border-width: 1px;
        border-color: Tokens.focus-ring;
        background: transparent;
    }`;

if (content.includes(oldSeekBar)) {
    content = content.replace(oldSeekBar, newSeekBar);
    console.log('SeekBar updated');
} else {
    console.log('SeekBar not matched');
}

// 7. TonalSlider: focus outline, thumb scaling, audio gradient
const oldTonalSlider = `export component TonalSlider inherits Rectangle {
    in property <float> minimum: 0;
    in property <float> maximum: 1;
    in-out property <float> value;
    in property <string> label;
    callback changed(float);
    horizontal-stretch: 1;
    min-height: TouchStyle.mobile ? Tokens.metric-control-xl : Tokens.metric-control-sm;
    preferred-height: Tokens.metric-control-xl;
    vertical-stretch: 1;
    forward-focus: native-input;
    min-width: 40px;
    private property <float> ratio: maximum > minimum ? clamp((value - minimum) / (maximum - minimum), 0, 1) : 0;
    private property <length> thumb-size: 18px;
    function change-at(position: length) {
        root.value = root.minimum + clamp(position / max(1px, root.width), 0, 1) * (root.maximum - root.minimum);
        root.changed(root.value);
    }
    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: Tokens.radius-sm; hovered: slider-touch.has-hover; focused: native-input.has-focus; pressed: slider-touch.pressed; light-base: false; }
    Rectangle {
        x: root.thumb-size / 2; y: (root.height - 8px) / 2; width: root.width - root.thumb-size; height: 8px;
        border-radius: Tokens.radius-xs; background: Tokens.neutral-300;
        Rectangle { x: 0px; y: 0px; width: parent.width * root.ratio; height: 100%; border-radius: Tokens.radius-xs; background: Tokens.brand-500; }
    }
    Rectangle {
        x: (root.width - root.thumb-size) * root.ratio; y: (root.height - root.thumb-size) / 2;
        width: root.thumb-size; height: root.thumb-size; border-radius: root.thumb-size / 2;
        background: Tokens.brand-300;
    }`;

const newTonalSlider = `export component TonalSlider inherits Rectangle {
    in property <float> minimum: 0;
    in property <float> maximum: 1;
    in-out property <float> value;
    in property <string> label;
    callback changed(float);
    horizontal-stretch: 1;
    min-height: TouchStyle.mobile ? Tokens.metric-control-xl : Tokens.metric-control-sm;
    preferred-height: Tokens.metric-control-xl;
    vertical-stretch: 1;
    forward-focus: native-input;
    min-width: 40px;
    private property <float> ratio: maximum > minimum ? clamp((value - minimum) / (maximum - minimum), 0, 1) : 0;
    private property <bool> active: slider-touch.has-hover || slider-touch.pressed || native-input.has-focus;
    private property <length> thumb-size: root.active ? 18px : 14px;
    animate thumb-size { duration: Motion.feedback; easing: ease-out; }
    function change-at(position: length) {
        root.value = root.minimum + clamp(position / max(1px, root.width), 0, 1) * (root.maximum - root.minimum);
        root.changed(root.value);
    }
    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: Tokens.radius-sm; hovered: slider-touch.has-hover; focused: native-input.has-focus; pressed: slider-touch.pressed; light-base: false; }
    // Slider groove
    Rectangle {
        x: root.thumb-size / 2; y: (root.height - 6px) / 2; width: root.width - root.thumb-size; height: 6px;
        border-radius: 3px; background: Tokens.neutral-300;
        Rectangle { x: 0px; y: 0px; width: parent.width * root.ratio; height: 100%; border-radius: 3px; background: @linear-gradient(90deg, Tokens.brand-500 0%, Tokens.brand-300 100%); }
    }
    // Thumb halo on hover / focus
    if root.active: Rectangle {
        x: (root.width - root.thumb-size - 6px) * root.ratio; y: (root.height - root.thumb-size - 6px) / 2;
        width: root.thumb-size + 6px; height: root.thumb-size + 6px; border-radius: self.width / 2;
        background: Tokens.brand-300.with-alpha(0.25);
    }
    // Thumb
    Rectangle {
        x: (root.width - root.thumb-size) * root.ratio; y: (root.height - root.thumb-size) / 2;
        width: root.thumb-size; height: root.thumb-size; border-radius: root.thumb-size / 2;
        background: Tokens.brand-300;
    }
    // Visible focus outline for keyboard accessibility (U-07)
    if native-input.has-focus: Rectangle {
        x: 0px; y: (root.height - 22px) / 2;
        width: 100%; height: 22px;
        border-radius: 11px;
        border-width: 1.5px;
        border-color: Tokens.focus-ring;
        background: transparent;
    }`;

if (content.includes(oldTonalSlider)) {
    content = content.replace(oldTonalSlider, newTonalSlider);
    console.log('TonalSlider updated');
} else {
    console.log('TonalSlider not matched');
}

// 8. SettingsRow & SwitchRow: focus outlines
const oldSettingsGloss = `    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: root.border-radius; hovered: touch.has-hover; focused: focus-scope.has-focus; pressed: touch.pressed; light-base: false; }
    row-content := HorizontalLayout {`;
const newSettingsGloss = `    Gloss { x: 0px; y: 0px; width: 100%; height: 100%; border-radius: root.border-radius; hovered: touch.has-hover; focused: focus-scope.has-focus; pressed: touch.pressed; light-base: false; }
    if focus-scope.has-focus: Rectangle {
        x: 0px; y: 0px; width: 100%; height: 100%;
        border-radius: root.border-radius;
        border-width: 1px;
        border-color: Tokens.focus-ring;
        background: transparent;
    }
    row-content := HorizontalLayout {`;

if (content.includes(oldSettingsGloss)) {
    content = content.replaceAll(oldSettingsGloss, newSettingsGloss);
    console.log('SettingsRow/SwitchRow focus rings updated');
} else {
    console.log('SettingsRow/SwitchRow gloss not matched');
}

if (isCrlf) {
    content = content.replace(/\n/g, '\r\n');
}
fs.writeFileSync('ui/shared/controls.slint', content, 'utf8');
console.log('ui/shared/controls.slint written successfully');

