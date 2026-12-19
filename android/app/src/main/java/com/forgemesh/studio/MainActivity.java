package com.forgemesh.studio;

import android.app.Activity;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.text.SimpleDateFormat;
import java.util.Arrays;
import java.util.Date;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * ForgeMesh Studio v1.3.0 — 100% Custom-Made Monochrome 3D Modeling & Film Animator Studio UI:
 * - Zero stock Android PopupMenu / AlertDialog / Toast.
 * - True edge-to-edge immersive fullscreen (0dp wasted top padding).
 * - Connected Top Bar with crisp curved U-turn Undo/Redo icons at left-front + file/edit/add/mod/view/explorer/anim/mode tabs.
 * - Custom Monochrome Film Animator Timeline & Dopesheet Scrubber (1..120 frames, 24/30/60 FPS, Play/Pause/Stop,
 *   Prev/Next Keyframe, Auto-Key REC, Object & Camera Keyframes, Onion Skinning, Easing curves, Film Presets).
 * - Real Animated Exports: .glb (glTF 2.0 animations), .fbx (FBX 7.4 AnimationCurve), .usda (USD timeSamples), .obj, .stl, .png.
 */
public class MainActivity extends Activity {
    private static final int REQ_OPEN_OBJ = 101;
    private ForgeWgpuView glView;
    private FrameLayout rootLayout;
    private View editorChrome;
    private LinearLayout mainMenuOverlay;
    private LinearLayout projectGridContainer;
    private View resumeBtn;
    private TextView modeTabLabel;
    private ImageView modeTabIcon;
    private TextView explorerTabLabel;
    private ImageView explorerTabIcon;
    private TextView animTabLabel;
    private ImageView animTabIcon;
    private TextView statsBadge;
    private TextView studioToastPill;
    private LinearLayout bottomDockRow;
    private LinearLayout explorerDrawer;
    private LinearLayout explorerTreeContainer;
    private LinearLayout inspectorContainer;
    private FrameLayout timelinePanel;
    private LinearLayout uvPanel;
    private LinearLayout knifeHudPill;
    private TextView kfBtnNew, kfBtnMid, kfBtnThru, kfBtnX, kfBtnY, kfBtnZ, kfBtnAngle, kfBtnCancel;
    private UvEditorView uvEditorView;
    private String lastDockJson = "";
    private LinearLayout animWindowBody;
    private View animCornerGrip;
    private View animPaneTimeline;
    private View animPaneGraph;
    private GraphEditorView graphEditorView;
    private View animPanePresets;
    private View animPaneExport;
    private LinearLayout animSubTabTimeline;
    private LinearLayout animSubTabGraph;
    private LinearLayout animSubTabPresets;
    private LinearLayout animSubTabExport;
    private ImageView animCollapseBtn;
    private TimelineScrubberView timelineScrubber;
    private ImageView tlPlayIcon;
    private TextView tlPlayLbl;
    private TextView tlFrameBadge;
    private ImageView tlRecIcon;
    private TextView tlRecLbl;
    private ImageView tlCamTrackIcon;
    private TextView tlCamTrackLbl;
    private ImageView tlOnionIcon;
    private TextView tlOnionLbl;
    private TextView tlEaseLbl;
    private TextView tlFpsLbl;
    private ImageView presetRecIcon;
    private TextView presetRecLbl;
    private ImageView presetCamTrackIcon;
    private TextView presetCamTrackLbl;
    private ImageView presetOnionIcon;
    private TextView presetOnionLbl;
    private TextView presetEaseLbl;
    private TextView presetFpsLbl;
    private int animActiveSubTab = 0;
    private boolean animWinCollapsed = false;
    private boolean animWinInitialized = false;
    private int animWinX = 0;
    private int animWinY = 0;
    private int animWinW = 0;
    private int animWinH = 0;
    private FrameLayout popoverOverlay;
    private FrameLayout modalOverlay;
    private final Handler uiHandler = new Handler(Looper.getMainLooper());
    private Runnable hideToastTask;
    private boolean explorerOpen = false;
    private boolean multiSelectMode = false;
    private ImageView multiSelBtn;
    private TextView explorerTitleTv;
    private boolean timelineOpen = false;
    private boolean animPlaying = false;
    private boolean wireOverlayOn = false;
    private ImageView wireTopBtn;
    private boolean materialYouEnabled = false;
    private LinearLayout topBarWrapperRef;
    private View topBottomBorderRef;
    private FrameLayout bottomDockRef;
    private LinearLayout animTitleBarRef;
    private String activeMode = "mode_object";
    private String activeProjectName = "Scene_1";
    private boolean hasActiveSession = false;

    private final Runnable playbackUiTicker = new Runnable() {
        @Override
        public void run() {
            if (animPlaying) {
                refreshTimelineUi();
        String curDockJson = NativeBridge.getDockToolsJson();
        if (curDockJson != null && !curDockJson.equals(lastDockJson)) {
            rebuildBottomDock();
        }
        if (uvEditorView != null && uvPanel != null && uvPanel.getVisibility() == View.VISIBLE) {
            uvEditorView.refreshUvData();
        }
                uiHandler.postDelayed(this, 33);
            }
        }
    };

    private static final class MenuEntry {
        final String iconKey;
        final String label;
        final String badge;
        final Runnable action;
        MenuEntry(String iconKey, String label, String badge, Runnable action) {
            this.iconKey = iconKey;
            this.label = label;
            this.badge = badge;
            this.action = action;
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        materialYouEnabled = getSharedPreferences("forgemesh_prefs", MODE_PRIVATE)
            .getBoolean("material_you_enabled", false);
        applyImmersiveFullscreen();
        NativeBridge.initEngine();

        rootLayout = new FrameLayout(this);
        rootLayout.setBackgroundColor(Color.parseColor("#1E1E1E"));

        glView = new ForgeWgpuView(this);
        glView.setOnSceneChangedListener(this::refreshSceneUi);
        rootLayout.addView(glView, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Editor Chrome
        FrameLayout chrome = new FrameLayout(this);
        editorChrome = chrome;

        // 1. Connected Edge-to-Edge Top Bar (Undo & Redo prominent at left-front!)
        LinearLayout topBarWrapper = new LinearLayout(this);
        topBarWrapperRef = topBarWrapper;
        topBarWrapper.setOrientation(LinearLayout.VERTICAL);
        topBarWrapper.setBackgroundColor(Color.parseColor("#EE2C2C2C"));

        LinearLayout topBarOuter = new LinearLayout(this);
        topBarOuter.setOrientation(LinearLayout.HORIZONTAL);
        topBarOuter.setGravity(Gravity.CENTER_VERTICAL);
        topBarOuter.setMinimumHeight(dp(40));

        HorizontalScrollView topScroll = new HorizontalScrollView(this);
        topScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout topBarRow = new LinearLayout(this);
        topBarRow.setOrientation(LinearLayout.HORIZONTAL);
        topBarRow.setGravity(Gravity.CENTER_VERTICAL);

        topBarRow.addView(makeSpacer(dp(6)));
        topBarRow.addView(makeTopIconBtn("undo", true, () -> dispatchAndNotify("undo")));
        topBarRow.addView(makeTopIconBtn("redo", true, () -> dispatchAndNotify("redo")));
        topBarRow.addView(makeVerticalDivider());
        topBarRow.addView(makeTopIconTab("file", "File", this::showFileMenu, null, null));
        topBarRow.addView(makeVerticalDivider());
        topBarRow.addView(makeTopIconTab("edit", "Edit", this::showEditMenu, null, null));
        topBarRow.addView(makeVerticalDivider());
        topBarRow.addView(makeTopIconTab("plus", "Add", this::showAddMenu, null, null));
        topBarRow.addView(makeVerticalDivider());
        topBarRow.addView(makeTopIconTab("mod", "Mod", this::showModifiersMenu, null, null));
        topBarRow.addView(makeVerticalDivider());
        topBarRow.addView(makeTopIconTab("view", "View", this::showViewMenu, null, null));
        topBarRow.addView(makeVerticalDivider());
        topBarRow.addView(makeTopIconTab("light_sun", "Light", this::showLightingRenderPanel, null, null));
        topBarRow.addView(makeVerticalDivider());
        topBarRow.addView(makeTopIconTab("explorer", "Scene", v -> toggleExplorerDrawer(),
            iv -> explorerTabIcon = iv, tv -> explorerTabLabel = tv));
        topBarRow.addView(makeVerticalDivider());
        topBarRow.addView(makeTopIconTab("mode_animate", "Anim", v -> toggleTimelinePanel(),
            iv -> animTabIcon = iv, tv -> animTabLabel = tv));
        topBarRow.addView(makeVerticalDivider());
        topBarRow.addView(makeTopIconTab("add_cube", "Object ▾", this::showModeMenu,
            iv -> modeTabIcon = iv, tv -> modeTabLabel = tv));
        topBarRow.addView(makeVerticalDivider());

        topScroll.addView(topBarRow);
        topBarOuter.addView(topScroll, new LinearLayout.LayoutParams(
            0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        // Right-aligned quick studio icon (Wireframe toggle)
        LinearLayout quickRight = new LinearLayout(this);
        quickRight.setOrientation(LinearLayout.HORIZONTAL);
        quickRight.setGravity(Gravity.CENTER_VERTICAL);
        quickRight.setPadding(dp(4), 0, dp(8), 0);
        wireTopBtn = makeTopIconBtn("wireframe", false, () -> {
            wireOverlayOn = !wireOverlayOn;
            wireTopBtn.setImageDrawable(new OutlineIconDrawable(this, "wireframe", wireOverlayOn));
            glView.toggleWireframe();
            showStudioToast(wireOverlayOn ? "Wireframe Overlay: ON" : "Wireframe Overlay: OFF");
        });
        quickRight.addView(wireTopBtn);
        topBarOuter.addView(quickRight, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        topBarWrapper.addView(topBarOuter, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        View topBottomBorder = new View(this);
        topBottomBorderRef = topBottomBorder;
        topBottomBorder.setBackgroundColor(Color.parseColor("#666666"));
        topBarWrapper.addView(topBottomBorder, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(1)));

        chrome.addView(topBarWrapper, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));

        // 2. Micro stats readout
        statsBadge = new TextView(this);
        statsBadge.setTextSize(10.5f);
        statsBadge.setTypeface(Typeface.MONOSPACE);
        statsBadge.setTextColor(Color.parseColor("#B8BCC4"));
        statsBadge.setPadding(dp(8), dp(4), dp(8), dp(4));
        GradientDrawable badgeBg = new GradientDrawable();
        badgeBg.setColor(Color.parseColor("#99181818"));
        badgeBg.setStroke(dp(1), Color.parseColor("#3A3A3A"));
        badgeBg.setCornerRadius(dp(6));
        statsBadge.setBackground(badgeBg);
        FrameLayout.LayoutParams sLp = new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP | Gravity.START);
        sLp.setMargins(dp(10), dp(48), 0, 0);
        chrome.addView(statsBadge, sLp);

        // 3. Custom Floating Studio Toast Pill
        studioToastPill = new TextView(this);
        studioToastPill.setTextSize(11.5f);
        studioToastPill.setTypeface(Typeface.MONOSPACE);
        studioToastPill.setTextColor(Color.WHITE);
        studioToastPill.setPadding(dp(14), dp(6), dp(14), dp(6));
        GradientDrawable toastBg = new GradientDrawable();
        toastBg.setColor(Color.parseColor("#EE222222"));
        toastBg.setStroke(dp(1), Color.parseColor("#7A7A7A"));
        toastBg.setCornerRadius(dp(16));
        studioToastPill.setBackground(toastBg);
        studioToastPill.setVisibility(View.GONE);
        FrameLayout.LayoutParams tLp = new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        tLp.setMargins(0, dp(48), 0, 0);
        chrome.addView(studioToastPill, tLp);

        // 4. Collapsible Explorer & Properties Inspector Drawer (Right side)
        explorerDrawer = buildExplorerDrawer();
        explorerDrawer.setVisibility(View.GONE);
        FrameLayout.LayoutParams exLp = new FrameLayout.LayoutParams(
            dp(242), ViewGroup.LayoutParams.MATCH_PARENT, Gravity.END);
        exLp.setMargins(0, dp(42), dp(6), dp(74));
        chrome.addView(explorerDrawer, exLp);

        // 5. Floating Pill Bottom Dock
        LinearLayout bottomStack = new LinearLayout(this);
        bottomStack.setOrientation(LinearLayout.VERTICAL);
        bottomStack.setGravity(Gravity.CENTER_HORIZONTAL);

        FrameLayout bottomDock = new FrameLayout(this);
        bottomDockRef = bottomDock;
        GradientDrawable dockBg = new GradientDrawable();
        dockBg.setColor(Color.parseColor("#EC2B2B2B"));
        dockBg.setCornerRadius(dp(18));
        dockBg.setStroke(dp(1), Color.parseColor("#747474"));
        bottomDock.setBackground(dockBg);
        bottomDock.setPadding(dp(8), dp(5), dp(8), dp(5));

        HorizontalScrollView botScroll = new HorizontalScrollView(this);
        botScroll.setHorizontalScrollBarEnabled(false);
        bottomDockRow = new LinearLayout(this);
        bottomDockRow.setOrientation(LinearLayout.HORIZONTAL);
        bottomDockRow.setGravity(Gravity.CENTER_VERTICAL);
        botScroll.addView(bottomDockRow);
        bottomDock.addView(botScroll);

        LinearLayout.LayoutParams dockLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        dockLp.setMargins(dp(12), 0, dp(12), dp(10));
        bottomStack.addView(bottomDock, dockLp);

        chrome.addView(bottomStack, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL));

        // 5b. Desktop-Style Movable & Resizable Film Animator Window (floats freely over viewport)
        timelinePanel = buildFilmTimelinePanel();
        timelinePanel.setVisibility(View.GONE);
        chrome.addView(timelinePanel, new FrameLayout.LayoutParams(dp(380), dp(176), Gravity.TOP | Gravity.START));

        chrome.setVisibility(View.GONE);
        rootLayout.addView(chrome, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // 5a. Floating Compact Blender Knife HUD Pill (only visible while Knife tool is active)
        knifeHudPill = buildKnifeHudPill();
        knifeHudPill.setVisibility(View.GONE);
        FrameLayout.LayoutParams kfLp = new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        kfLp.gravity = Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL;
        kfLp.setMargins(0, 0, 0, dp(74));
        rootLayout.addView(knifeHudPill, kfLp);

        // 5b. Floating 2D UV Canvas Editor Panel (auto-opens in UV / Retopo mode)
        uvPanel = buildUvCanvasPanel();
        uvPanel.setVisibility(View.GONE);
        FrameLayout.LayoutParams uvLp = new FrameLayout.LayoutParams(dp(236), dp(264));
        uvLp.gravity = Gravity.BOTTOM | Gravity.START;
        uvLp.setMargins(dp(12), 0, 0, dp(76));
        rootLayout.addView(uvPanel, uvLp);

        // 6. Exact 2-Column Split Main Menu
        mainMenuOverlay = buildSplitMainMenu();
        rootLayout.addView(mainMenuOverlay, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // 7. Custom Popover Menu Overlay
        popoverOverlay = new FrameLayout(this);
        popoverOverlay.setVisibility(View.GONE);
        popoverOverlay.setBackgroundColor(Color.parseColor("#33000000"));
        popoverOverlay.setOnClickListener(v -> dismissPopovers());
        rootLayout.addView(popoverOverlay, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // 8. Custom Monochrome Modal Dialog Overlay
        modalOverlay = new FrameLayout(this);
        modalOverlay.setVisibility(View.GONE);
        modalOverlay.setBackgroundColor(Color.parseColor("#99000000"));
        modalOverlay.setOnClickListener(v -> dismissModal());
        rootLayout.addView(modalOverlay, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        applyThemeLive();
        rebuildBottomDock();
        refreshSceneUi();
        refreshProjectList();
        setContentView(rootLayout);
    }

    // ==================== OPTIONAL MATERIAL YOU (DYNAMIC COLOR) THEME ====================

    private int withAlpha(int color, int alpha) {
        return Color.argb(alpha, Color.red(color), Color.green(color), Color.blue(color));
    }

    private int sysColor(int resId, int fallback) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            try { return getColor(resId); } catch (Exception ignored) {}
        }
        return fallback;
    }

    private int cSurface(int alpha) {
        if (!materialYouEnabled) return withAlpha(Color.parseColor("#2C2C2C"), alpha);
        int base = sysColor(android.R.color.system_neutral1_900, Color.parseColor("#1D1B22"));
        return withAlpha(base, alpha);
    }

    private int cPanelBg(int alpha) {
        if (!materialYouEnabled) return withAlpha(Color.parseColor("#202020"), alpha);
        int base = sysColor(android.R.color.system_neutral2_900, Color.parseColor("#221F2A"));
        return withAlpha(base, alpha);
    }

    private int cChipBg() {
        if (!materialYouEnabled) return Color.parseColor("#2E3034");
        return sysColor(android.R.color.system_neutral2_800, Color.parseColor("#312D3C"));
    }

    private int cBorder() {
        if (!materialYouEnabled) return Color.parseColor("#666666");
        return sysColor(android.R.color.system_neutral2_600, Color.parseColor("#6E6780"));
    }

    private int cAccent() {
        if (!materialYouEnabled) return Color.parseColor("#FF9A3C");
        return sysColor(android.R.color.system_accent1_200, Color.parseColor("#B8C4FF"));
    }

    private int cPillActiveBg() {
        if (!materialYouEnabled) return Color.parseColor("#F2F2F2");
        return sysColor(android.R.color.system_accent1_200, Color.parseColor("#C2CCFF"));
    }

    private int cPillActiveFg() {
        if (!materialYouEnabled) return Color.parseColor("#161616");
        return sysColor(android.R.color.system_accent1_900, Color.parseColor("#141930"));
    }

    private void toggleMaterialYouTheme() {
        materialYouEnabled = !materialYouEnabled;
        getSharedPreferences("forgemesh_prefs", MODE_PRIVATE)
            .edit()
            .putBoolean("material_you_enabled", materialYouEnabled)
            .apply();
        applyThemeLive();
        rebuildBottomDock();
        refreshSceneUi();
        String label = materialYouEnabled
            ? (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S ? "Theme: Material You (Dynamic)" : "Theme: Dynamic Accent")
            : "Theme: Studio Monochrome";
        showStudioToast(label);
    }

    private void applyThemeLive() {
        if (topBarWrapperRef != null) {
            topBarWrapperRef.setBackgroundColor(cSurface(0xEE));
        }
        if (topBottomBorderRef != null) {
            topBottomBorderRef.setBackgroundColor(cBorder());
        }
        if (bottomDockRef != null) {
            GradientDrawable dockBg = new GradientDrawable();
            dockBg.setColor(cSurface(0xEC));
            dockBg.setCornerRadius(dp(18));
            dockBg.setStroke(dp(1), cBorder());
            bottomDockRef.setBackground(dockBg);
        }
        if (explorerDrawer != null) {
            GradientDrawable exBg = new GradientDrawable();
            exBg.setColor(cPanelBg(0xEE));
            exBg.setStroke(dp(1), cBorder());
            exBg.setCornerRadius(dp(12));
            explorerDrawer.setBackground(exBg);
        }
        if (knifeHudPill != null) {
            GradientDrawable kBg = new GradientDrawable();
            kBg.setColor(cSurface(0xEE));
            kBg.setCornerRadius(dp(16));
            kBg.setStroke(dp(1), cBorder());
            knifeHudPill.setBackground(kBg);
        }
        if (uvPanel != null) {
            GradientDrawable uvBg = new GradientDrawable();
            uvBg.setColor(cPanelBg(0xF2));
            uvBg.setCornerRadius(dp(12));
            uvBg.setStroke(dp(1), cBorder());
            uvPanel.setBackground(uvBg);
        }
        if (uvEditorView != null) {
            uvEditorView.setAccentColor(cAccent());
        }
        if (graphEditorView != null) {
            graphEditorView.setAccentColor(cAccent());
        }
        if (timelinePanel != null) {
            GradientDrawable tlBg = new GradientDrawable();
            tlBg.setColor(cPanelBg(0xF2));
            tlBg.setCornerRadius(dp(11));
            tlBg.setStroke(dp(1), cBorder());
            timelinePanel.setBackground(tlBg);
        }
        if (animTitleBarRef != null) {
            animTitleBarRef.setBackgroundColor(cChipBg());
        }
        if (statsBadge != null) {
            GradientDrawable bBg = new GradientDrawable();
            bBg.setColor(cPanelBg(0xA8));
            bBg.setStroke(dp(1), cBorder());
            bBg.setCornerRadius(dp(6));
            statsBadge.setBackground(bBg);
        }
        if (studioToastPill != null) {
            GradientDrawable tBg = new GradientDrawable();
            tBg.setColor(cPanelBg(0xEE));
            tBg.setStroke(dp(1), cAccent());
            tBg.setCornerRadius(dp(16));
            studioToastPill.setBackground(tBg);
        }
        setTopTabHighlight(explorerTabIcon, explorerTabLabel, "explorer", explorerOpen);
        setTopTabHighlight(animTabIcon, animTabLabel, "mode_animate", timelineOpen);
    }

    private void applyImmersiveFullscreen() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(lp);
        }
        View decor = getWindow().getDecorView();
        decor.setSystemUiVisibility(
            View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_FULLSCREEN
        );
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) applyImmersiveFullscreen();
    }

    // ==================== DESKTOP-STYLE MOVABLE & RESIZABLE ANIMATOR WINDOW ====================

    private FrameLayout buildFilmTimelinePanel() {
        FrameLayout win = new FrameLayout(this);
        win.setClickable(true);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#F21E1E1E"));
        bg.setCornerRadius(dp(11));
        bg.setStroke(dp(1), Color.parseColor("#727272"));
        win.setBackground(bg);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
            win.setElevation(dp(8));
        }

        LinearLayout inner = new LinearLayout(this);
        inner.setOrientation(LinearLayout.VERTICAL);

        // 1. Top Edge Vertical Resize Grip
        FrameLayout topResizeZone = new FrameLayout(this);
        View topPill = new View(this);
        GradientDrawable pillBg = new GradientDrawable();
        pillBg.setColor(Color.parseColor("#5C6068"));
        pillBg.setCornerRadius(dp(2));
        topPill.setBackground(pillBg);
        topResizeZone.addView(topPill, new FrameLayout.LayoutParams(dp(36), dp(3), Gravity.CENTER));
        attachTopResizeTouch(topResizeZone);
        inner.addView(topResizeZone, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(10)));

        // 2. Desktop Title Bar (Grip Icon + Icon/Micro-Label Desktop Tabs + Icon Window Controls)
        LinearLayout titleBar = new LinearLayout(this);
        animTitleBarRef = titleBar;
        titleBar.setOrientation(LinearLayout.HORIZONTAL);
        titleBar.setGravity(Gravity.CENTER_VERTICAL);
        titleBar.setBackgroundColor(Color.parseColor("#2A2B2E"));
        titleBar.setPadding(dp(6), dp(2), dp(6), dp(2));

        ImageView dragGrip = new ImageView(this);
        dragGrip.setPadding(dp(3), dp(5), dp(5), dp(5));
        dragGrip.setImageDrawable(new OutlineIconDrawable(this, "grip", Color.parseColor("#9AA0AA")));
        attachWindowDragTouch(dragGrip);
        titleBar.addView(dragGrip, new LinearLayout.LayoutParams(dp(22), dp(26)));

        HorizontalScrollView tabScroll = new HorizontalScrollView(this);
        tabScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout tabStrip = new LinearLayout(this);
        tabStrip.setOrientation(LinearLayout.HORIZONTAL);
        tabStrip.setGravity(Gravity.CENTER_VERTICAL);

        animSubTabTimeline = makeDesktopSubTab("timeline", "Time", 0);
        animSubTabGraph = makeDesktopSubTab("graph", "Graph", 1);
        animSubTabPresets = makeDesktopSubTab("presets", "Presets", 2);
        animSubTabExport = makeDesktopSubTab("export_glb", "Export", 3);
        tabStrip.addView(animSubTabTimeline);
        tabStrip.addView(makeSpacer(dp(3)));
        tabStrip.addView(animSubTabGraph);
        tabStrip.addView(makeSpacer(dp(3)));
        tabStrip.addView(animSubTabPresets);
        tabStrip.addView(makeSpacer(dp(3)));
        tabStrip.addView(animSubTabExport);
        tabScroll.addView(tabStrip);
        titleBar.addView(tabScroll, new LinearLayout.LayoutParams(
            0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        attachWindowDragTouch(titleBar);

        titleBar.addView(makeWinIconCtrl("dock", v -> dockAnimatorWindow(false)));
        titleBar.addView(makeSpacer(dp(2)));
        animCollapseBtn = makeWinIconCtrl("collapse", v -> toggleAnimatorCollapsed());
        titleBar.addView(animCollapseBtn);
        titleBar.addView(makeSpacer(dp(2)));
        titleBar.addView(makeWinIconCtrl("close", v -> closeAnimatorWindow()));

        inner.addView(titleBar, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(30)));

        View titleDivider = new View(this);
        titleDivider.setBackgroundColor(Color.parseColor("#4A4C52"));
        inner.addView(titleDivider, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(1)));

        // 3. Window Body (3 Desktop Tab Panes)
        animWindowBody = new LinearLayout(this);
        animWindowBody.setOrientation(LinearLayout.VERTICAL);
        animWindowBody.setPadding(dp(8), dp(6), dp(8), dp(8));

        animPaneTimeline = buildAnimatorTimelinePane();
        animPaneGraph = buildAnimatorGraphPane();
        animPanePresets = buildAnimatorPresetsPane();
        animPaneExport = buildAnimatorExportPane();

        animWindowBody.addView(animPaneTimeline, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        animWindowBody.addView(animPaneGraph, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        animWindowBody.addView(animPanePresets, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        animWindowBody.addView(animPaneExport, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        inner.addView(animWindowBody, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        win.addView(inner, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // 4. Bottom-Right 2D Corner Resize Grip
        animCornerGrip = new View(this) {
            private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
// __NEXT_CHUNK__