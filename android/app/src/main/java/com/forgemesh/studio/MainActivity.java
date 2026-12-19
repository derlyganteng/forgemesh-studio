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
            {
                p.setColor(Color.parseColor("#8C929C"));
                p.setStrokeWidth(1.5f * getResources().getDisplayMetrics().density);
                p.setStrokeCap(Paint.Cap.ROUND);
            }
            @Override
            protected void onDraw(Canvas c) {
                float w = getWidth();
                float h = getHeight();
                float pad = 5f * getResources().getDisplayMetrics().density;
                for (int i = 0; i < 3; i++) {
                    float off = (4f + i * 4.2f) * getResources().getDisplayMetrics().density;
                    c.drawLine(w - pad - off, h - pad, w - pad, h - pad - off, p);
                }
            }
        };
        attachCornerResizeTouch(animCornerGrip);
        win.addView(animCornerGrip, new FrameLayout.LayoutParams(
            dp(26), dp(26), Gravity.BOTTOM | Gravity.END));

        selectAnimatorSubTab(0);
        return win;
    }

    private LinearLayout buildAnimatorTimelinePane() {
        LinearLayout pane = new LinearLayout(this);
        pane.setOrientation(LinearLayout.VERTICAL);

        // Row 1: Pure Icon-First Transport + Keyframe/Camera/Onion/Curve/FPS Strip (micro-labels)
        HorizontalScrollView rowScroll = new HorizontalScrollView(this);
        rowScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);

        row.addView(makeIconMicroBtn("anim_key_prev", "Prev", () -> dispatchAndNotify("anim_key_prev"), null, null));
        row.addView(makeIconMicroBtn("anim_play", "Play", () -> dispatchAndNotify("anim_play"),
            iv -> tlPlayIcon = iv, tv -> tlPlayLbl = tv));
        row.addView(makeIconMicroBtn("anim_stop", "Stop", () -> dispatchAndNotify("anim_stop"), null, null));
        row.addView(makeIconMicroBtn("anim_key_next", "Next", () -> dispatchAndNotify("anim_key_next"), null, null));
        row.addView(makeSpacer(dp(4)));

        tlFrameBadge = new TextView(this);
        tlFrameBadge.setText("001/120");
        tlFrameBadge.setTextSize(9.5f);
        tlFrameBadge.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tlFrameBadge.setTextColor(Color.WHITE);
        tlFrameBadge.setPadding(dp(7), dp(5), dp(7), dp(5));
        GradientDrawable fbg = new GradientDrawable();
        fbg.setColor(Color.parseColor("#141414"));
        fbg.setCornerRadius(dp(6));
        fbg.setStroke(dp(1), Color.parseColor("#4A4A4A"));
        tlFrameBadge.setBackground(fbg);
        row.addView(tlFrameBadge);
        row.addView(makeSpacer(dp(4)));

        row.addView(makeIconMicroBtn("anim_auto_key", "Rec", () -> dispatchAndNotify("anim_auto_key"),
            iv -> tlRecIcon = iv, tv -> tlRecLbl = tv));
        row.addView(makeIconMicroBtn("anim_key_insert", "+Key", () -> dispatchAndNotify("anim_key_insert"), null, null));
        row.addView(makeIconMicroBtn("anim_key_delete", "-Key", () -> dispatchAndNotify("anim_key_delete"), null, null));
        row.addView(makeIconMicroBtn("anim_cam_key", "Cam", () -> dispatchAndNotify("anim_cam_key"), null, null));
        row.addView(makeIconMicroBtn("anim_cam_track", "Track", () -> dispatchAndNotify("anim_cam_track"),
            iv -> tlCamTrackIcon = iv, tv -> tlCamTrackLbl = tv));
        row.addView(makeIconMicroBtn("anim_onion", "Onion", () -> dispatchAndNotify("anim_onion"),
            iv -> tlOnionIcon = iv, tv -> tlOnionLbl = tv));
        row.addView(makeIconMicroBtn("anim_cycle_ease", "Bezier", () -> dispatchAndNotify("anim_cycle_ease"),
            null, tv -> tlEaseLbl = tv));
        row.addView(makeIconMicroBtn("fps", "24", () -> dispatchAndNotify("anim_cycle_fps"),
            null, tv -> tlFpsLbl = tv));

        rowScroll.addView(row);
        pane.addView(rowScroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Row 2: Resizable Desktop Dopesheet Scrubber
        timelineScrubber = new TimelineScrubberView(this);
        timelineScrubber.setOnScrubListener(frame -> {
            NativeBridge.setFrame((float) frame);
            glView.reloadMesh();
            refreshTimelineUi();
        });
        LinearLayout.LayoutParams sLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f);
        sLp.topMargin = dp(5);
        pane.addView(timelineScrubber, sLp);

        return pane;
    }

    private View buildAnimatorGraphPane() {
        LinearLayout wrap = new LinearLayout(this);
        wrap.setOrientation(LinearLayout.VERTICAL);

        LinearLayout legend = new LinearLayout(this);
        legend.setOrientation(LinearLayout.HORIZONTAL);
        legend.setGravity(Gravity.CENTER_VERTICAL);
        legend.setPadding(dp(2), 0, dp(2), dp(4));
        TextView lbl = new TextView(this);
        lbl.setText("F-Curves  X(Red)  Y(Green)  Z(Blue)");
        lbl.setTextSize(10f);
        lbl.setTextColor(0xFFA8B0BC);
        legend.addView(lbl, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        legend.addView(makeMiniChip("+Key (I)", v -> dispatchAndNotify("anim_insert_key")));
        wrap.addView(legend);

        graphEditorView = new GraphEditorView(this);
        graphEditorView.setAccentColor(cAccent());
        graphEditorView.setOnScrubListener(f -> {
            NativeBridge.setFrame((float) f);
            glView.reloadMesh();
            refreshTimelineUi();
        });
        wrap.addView(graphEditorView, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        return wrap;
    }

    private ScrollView buildAnimatorPresetsPane() {
        ScrollView sv = new ScrollView(this);
        sv.setVerticalScrollBarEnabled(false);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);

        // Motion Presets (Icon + 1-word label only)
        LinearLayout presetRow = new LinearLayout(this);
        presetRow.setOrientation(LinearLayout.HORIZONTAL);
        presetRow.addView(makeIconTile("anim_preset_turntable", "360°",
            () -> dispatchAndNotify("anim_preset_turntable")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        presetRow.addView(makeSpacer(dp(6)));
        presetRow.addView(makeIconTile("anim_preset_bounce", "Bounce",
            () -> dispatchAndNotify("anim_preset_bounce")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        presetRow.addView(makeSpacer(dp(6)));
        presetRow.addView(makeIconTile("anim_preset_float", "Float",
            () -> dispatchAndNotify("anim_preset_float")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        col.addView(presetRow, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Animator Tools Row (Icons + micro-labels)
        HorizontalScrollView toolsScroll = new HorizontalScrollView(this);
        toolsScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout toolsRow = new LinearLayout(this);
        toolsRow.setOrientation(LinearLayout.HORIZONTAL);
        toolsRow.setGravity(Gravity.CENTER_VERTICAL);
        toolsRow.setPadding(0, dp(6), 0, 0);

        toolsRow.addView(makeIconMicroBtn("anim_key_insert", "+Key", () -> dispatchAndNotify("anim_key_insert"), null, null));
        toolsRow.addView(makeIconMicroBtn("anim_key_delete", "-Key", () -> dispatchAndNotify("anim_key_delete"), null, null));
        toolsRow.addView(makeIconMicroBtn("anim_cam_key", "Cam", () -> dispatchAndNotify("anim_cam_key"), null, null));
        toolsRow.addView(makeIconMicroBtn("anim_auto_key", "Rec", () -> dispatchAndNotify("anim_auto_key"),
            iv -> presetRecIcon = iv, tv -> presetRecLbl = tv));
        toolsRow.addView(makeIconMicroBtn("anim_cam_track", "Track", () -> dispatchAndNotify("anim_cam_track"),
            iv -> presetCamTrackIcon = iv, tv -> presetCamTrackLbl = tv));
        toolsRow.addView(makeIconMicroBtn("anim_onion", "Onion", () -> dispatchAndNotify("anim_onion"),
            iv -> presetOnionIcon = iv, tv -> presetOnionLbl = tv));
        toolsRow.addView(makeIconMicroBtn("anim_cycle_ease", "Bezier", () -> dispatchAndNotify("anim_cycle_ease"),
            null, tv -> presetEaseLbl = tv));
        toolsRow.addView(makeIconMicroBtn("fps", "24", () -> dispatchAndNotify("anim_cycle_fps"),
            null, tv -> presetFpsLbl = tv));

        toolsScroll.addView(toolsRow);
        col.addView(toolsScroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        sv.addView(col);
        return sv;
    }

    private ScrollView buildAnimatorExportPane() {
        ScrollView sv = new ScrollView(this);
        sv.setVerticalScrollBarEnabled(false);
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setPadding(0, dp(4), 0, 0);

        row.addView(makeIconTile("export_glb", "GLB",
            () -> saveExport("export_glb", activeProjectName + ".glb")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(makeSpacer(dp(6)));
        row.addView(makeIconTile("export_fbx", "FBX",
            () -> saveExport("export_fbx", activeProjectName + ".fbx")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(makeSpacer(dp(6)));
        row.addView(makeIconTile("export_usda", "USD",
            () -> saveExport("export_usda", activeProjectName + ".usda")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(makeSpacer(dp(6)));
        row.addView(makeIconTile("render_quad", "PNG",
            () -> saveExport("render_quad", activeProjectName + "_4view.png")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        sv.addView(row);
        return sv;
    }

    private interface ViewRef<T> { void set(T v); }

    private LinearLayout makeIconTile(String iconKey, String label, Runnable action) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setGravity(Gravity.CENTER);
        card.setPadding(dp(6), dp(9), dp(6), dp(8));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#282A2E"));
        bg.setCornerRadius(dp(8));
        bg.setStroke(dp(1), Color.parseColor("#4D5058"));
        card.setBackground(bg);

        ImageView iv = new ImageView(this);
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, true));
        card.addView(iv, new LinearLayout.LayoutParams(dp(22), dp(22)));

        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(9.5f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setTextColor(Color.parseColor("#E6E8EC"));
        tv.setSingleLine(true);
        tv.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams tLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tLp.topMargin = dp(4);
        card.addView(tv, tLp);

        card.setOnClickListener(v -> action.run());
        return card;
    }

    private LinearLayout makeIconMicroBtn(String iconKey, String label, Runnable action,
                                          ViewRef<ImageView> iconOut, ViewRef<TextView> labelOut) {
        LinearLayout ll = new LinearLayout(this);
        ll.setOrientation(LinearLayout.VERTICAL);
        ll.setGravity(Gravity.CENTER);
        ll.setMinimumWidth(dp(34));
        ll.setPadding(dp(5), dp(3), dp(5), dp(3));

        ImageView iv = new ImageView(this);
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, Color.parseColor("#D4D8E0")));
        ll.addView(iv, new LinearLayout.LayoutParams(dp(16), dp(16)));

        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(8f);
        tv.setTypeface(Typeface.MONOSPACE);
        tv.setTextColor(Color.parseColor("#A8AEB8"));
        tv.setSingleLine(true);
        tv.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams tLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tLp.topMargin = dp(1);
        ll.addView(tv, tLp);

        if (iconOut != null) iconOut.set(iv);
        if (labelOut != null) labelOut.set(tv);

        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.rightMargin = dp(2);
        ll.setLayoutParams(lp);
        ll.setOnClickListener(v -> action.run());
        return ll;
    }

    private LinearLayout makeDesktopSubTab(String iconKey, String label, final int tabIdx) {
        LinearLayout tab = new LinearLayout(this);
        tab.setOrientation(LinearLayout.HORIZONTAL);
        tab.setGravity(Gravity.CENTER_VERTICAL);
        tab.setPadding(dp(7), dp(3), dp(8), dp(3));
        tab.setTag(iconKey);

        ImageView iv = new ImageView(this);
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, Color.parseColor("#A4AAB4")));
        tab.addView(iv, new LinearLayout.LayoutParams(dp(13), dp(13)));

        TextView tv = new TextView(this);
        tv.setText(" " + label);
        tv.setTextSize(9.5f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setTextColor(Color.parseColor("#A4AAB4"));
        tv.setSingleLine(true);
        tab.addView(tv);

        tab.setOnClickListener(v -> {
            if (animWinCollapsed) toggleAnimatorCollapsed();
            selectAnimatorSubTab(tabIdx);
        });
        return tab;
    }

    private void selectAnimatorSubTab(int tabIdx) {
        animActiveSubTab = tabIdx;
        animPaneTimeline.setVisibility(tabIdx == 0 ? View.VISIBLE : View.GONE);
        animPaneGraph.setVisibility(tabIdx == 1 ? View.VISIBLE : View.GONE);
        animPanePresets.setVisibility(tabIdx == 2 ? View.VISIBLE : View.GONE);
        animPaneExport.setVisibility(tabIdx == 3 ? View.VISIBLE : View.GONE);
        styleDesktopSubTab(animSubTabTimeline, tabIdx == 0);
        styleDesktopSubTab(animSubTabGraph, tabIdx == 1);
        styleDesktopSubTab(animSubTabPresets, tabIdx == 2);
        styleDesktopSubTab(animSubTabExport, tabIdx == 3);
    }

    private void styleDesktopSubTab(LinearLayout tab, boolean active) {
        GradientDrawable bg = new GradientDrawable();
        bg.setCornerRadius(dp(6));
        int color = active ? Color.parseColor("#FF9A3C") : Color.parseColor("#A4AAB4");
        if (active) {
            bg.setColor(Color.parseColor("#1A1A1C"));
            bg.setStroke(dp(1), color);
        } else {
            bg.setColor(Color.TRANSPARENT);
        }
        tab.setBackground(bg);
        String iconKey = (String) tab.getTag();
        ((ImageView) tab.getChildAt(0)).setImageDrawable(new OutlineIconDrawable(this, iconKey, color));
        ((TextView) tab.getChildAt(1)).setTextColor(color);
    }

    private ImageView makeWinIconCtrl(String iconKey, View.OnClickListener l) {
        ImageView iv = new ImageView(this);
        int p = dp(4);
        iv.setPadding(p, p, p, p);
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, Color.parseColor("#CFD4DC")));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#35373C"));
        bg.setCornerRadius(dp(5));
        iv.setBackground(bg);
        iv.setLayoutParams(new LinearLayout.LayoutParams(dp(22), dp(22)));
        iv.setOnClickListener(l);
        return iv;
    }

    private void dockAnimatorWindow(boolean notify) {
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int screenH = getResources().getDisplayMetrics().heightPixels;
        animWinW = Math.min(screenW - dp(20), dp(540));
        animWinH = Math.min((int) (screenH * 0.40f), dp(172));
        animWinX = Math.max(dp(10), (screenW - animWinW) / 2);
        animWinY = Math.max(dp(44), screenH - animWinH - dp(76));
        animWinCollapsed = false;
        animWinInitialized = true;
        applyAnimatorWindowLayout();
        if (notify) showStudioToast("Docked");
    }

    private void toggleAnimatorCollapsed() {
        animWinCollapsed = !animWinCollapsed;
        applyAnimatorWindowLayout();
    }

    private void closeAnimatorWindow() {
        timelineOpen = false;
        timelinePanel.setVisibility(View.GONE);
        setTopTabHighlight(animTabIcon, animTabLabel, "mode_animate", false);
    }

    private void applyAnimatorWindowLayout() {
        if (timelinePanel == null) return;
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int screenH = getResources().getDisplayMetrics().heightPixels;
        int minW = dp(264);
        int maxW = Math.max(minW, screenW - dp(12));
        int minH = dp(124);
        int maxH = Math.max(minH, (int) (screenH * 0.74f));

        animWinW = Math.max(minW, Math.min(maxW, animWinW));
        animWinH = Math.max(minH, Math.min(maxH, animWinH));

        int curH = animWinCollapsed ? dp(42) : animWinH;
        animWinX = Math.max(dp(4), Math.min(screenW - dp(80), animWinX));
        animWinY = Math.max(dp(42), Math.min(screenH - dp(44), animWinY));

        if (animWindowBody != null) {
            animWindowBody.setVisibility(animWinCollapsed ? View.GONE : View.VISIBLE);
        }
        if (animCornerGrip != null) {
            animCornerGrip.setVisibility(animWinCollapsed ? View.GONE : View.VISIBLE);
        }
        if (animCollapseBtn != null) {
            animCollapseBtn.setImageDrawable(new OutlineIconDrawable(
                this, animWinCollapsed ? "expand" : "collapse", Color.parseColor("#CFD4DC")));
        }

        FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) timelinePanel.getLayoutParams();
        if (lp == null) {
            lp = new FrameLayout.LayoutParams(animWinW, curH, Gravity.TOP | Gravity.START);
        }
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.width = animWinW;
        lp.height = curH;
        lp.leftMargin = animWinX;
        lp.topMargin = animWinY;
        timelinePanel.setLayoutParams(lp);
    }

    private void attachWindowDragTouch(View handle) {
        final float[] startRaw = new float[2];
        final int[] startPos = new int[2];
        handle.setOnTouchListener((v, e) -> {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    startRaw[0] = e.getRawX();
                    startRaw[1] = e.getRawY();
                    startPos[0] = animWinX;
                    startPos[1] = animWinY;
                    timelinePanel.bringToFront();
                    return true;
                case MotionEvent.ACTION_MOVE:
                    animWinX = startPos[0] + Math.round(e.getRawX() - startRaw[0]);
                    animWinY = startPos[1] + Math.round(e.getRawY() - startRaw[1]);
                    applyAnimatorWindowLayout();
                    return true;
                default:
                    return true;
            }
        });
    }

    private void attachTopResizeTouch(View handle) {
        final float[] startRawY = new float[1];
        final int[] startGeo = new int[2];
        handle.setOnTouchListener((v, e) -> {
            if (animWinCollapsed) return false;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    startRawY[0] = e.getRawY();
                    startGeo[0] = animWinY;
                    startGeo[1] = animWinH;
                    timelinePanel.bringToFront();
                    return true;
                case MotionEvent.ACTION_MOVE:
                    int dy = Math.round(e.getRawY() - startRawY[0]);
                    int screenH = getResources().getDisplayMetrics().heightPixels;
                    int minH = dp(124);
                    int maxH = Math.max(minH, (int) (screenH * 0.74f));
                    int bottomEdge = startGeo[0] + startGeo[1];
                    int newY = Math.max(dp(42), Math.min(bottomEdge - minH, startGeo[0] + dy));
                    int newH = Math.max(minH, Math.min(maxH, bottomEdge - newY));
                    animWinY = bottomEdge - newH;
                    animWinH = newH;
                    applyAnimatorWindowLayout();
                    return true;
                default:
                    return true;
            }
        });
    }

    private void attachCornerResizeTouch(View grip) {
        final float[] startRaw = new float[2];
        final int[] startSize = new int[2];
        grip.setOnTouchListener((v, e) -> {
            if (animWinCollapsed) return false;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    startRaw[0] = e.getRawX();
                    startRaw[1] = e.getRawY();
                    startSize[0] = animWinW;
                    startSize[1] = animWinH;
                    timelinePanel.bringToFront();
                    return true;
                case MotionEvent.ACTION_MOVE:
                    int dx = Math.round(e.getRawX() - startRaw[0]);
                    int dy = Math.round(e.getRawY() - startRaw[1]);
                    animWinW = startSize[0] + dx;
                    animWinH = startSize[1] + dy;
                    applyAnimatorWindowLayout();
                    return true;
                default:
                    return true;
            }
        });
    }

    private void toggleTimelinePanel() {
        timelineOpen = !timelineOpen;
        if (timelineOpen) {
            if (!animWinInitialized) dockAnimatorWindow(false);
            timelinePanel.setVisibility(View.VISIBLE);
            timelinePanel.bringToFront();
            setTopTabHighlight(animTabIcon, animTabLabel, "mode_animate", true);
            if (!"mode_animate".equals(activeMode)) {
                switchMode("mode_animate");
            } else {
                refreshTimelineUi();
            }
        } else {
            closeAnimatorWindow();
        }
    }

    private void refreshTimelineUi() {
        try {
            JSONObject tl = new JSONObject(NativeBridge.getTimelineJson());
            float frame = (float) tl.optDouble("frame", 1.0);
            int start = tl.optInt("start", 1);
            int end = tl.optInt("end", 120);
            int fps = tl.optInt("fps", 24);
            boolean playing = tl.optBoolean("playing", false);
            boolean autoKey = tl.optBoolean("auto_key", false);
            boolean onion = tl.optBoolean("onion_skin", false);
            boolean camTrack = tl.optBoolean("cam_track", false);
            String easing = tl.optString("easing", "Bezier");

            boolean wasPlaying = animPlaying;
            animPlaying = playing;
            if (playing && !wasPlaying) {
                uiHandler.removeCallbacks(playbackUiTicker);
                uiHandler.postDelayed(playbackUiTicker, 33);
            }

            int offIcon = Color.parseColor("#D4D8E0");
            int offLbl = Color.parseColor("#A8AEB8");
            int recCol = Color.parseColor("#FF4A4A");
            int cyanCol = Color.parseColor("#44C8F5");

            if (tlFrameBadge != null) {
                tlFrameBadge.setText(String.format(Locale.US, "%03d/%d", Math.round(frame), end));
                tlPlayIcon.setImageDrawable(new OutlineIconDrawable(this, playing ? "anim_pause" : "anim_play", true));
                tlPlayLbl.setText(playing ? "Pause" : "Play");
                tlFpsLbl.setText(String.valueOf(fps));
                tlEaseLbl.setText(easing);

                tlRecIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_auto_key", autoKey ? recCol : offIcon));
                tlRecLbl.setTextColor(autoKey ? recCol : offLbl);
                tlOnionIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_onion", onion ? cyanCol : offIcon));
                tlOnionLbl.setTextColor(onion ? cyanCol : offLbl);
                tlCamTrackIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_cam_track", camTrack ? cyanCol : offIcon));
                tlCamTrackLbl.setTextColor(camTrack ? cyanCol : offLbl);

                if (presetRecIcon != null) {
                    presetRecIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_auto_key", autoKey ? recCol : offIcon));
                    presetRecLbl.setTextColor(autoKey ? recCol : offLbl);
                    presetCamTrackIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_cam_track", camTrack ? cyanCol : offIcon));
                    presetCamTrackLbl.setTextColor(camTrack ? cyanCol : offLbl);
                    presetOnionIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_onion", onion ? cyanCol : offIcon));
                    presetOnionLbl.setTextColor(onion ? cyanCol : offLbl);
                    presetEaseLbl.setText(easing);
                    presetFpsLbl.setText(String.valueOf(fps));
                }

                JSONArray okArr = tl.optJSONArray("obj_keys");
                int[] ok = new int[okArr != null ? okArr.length() : 0];
                for (int i = 0; i < ok.length; i++) ok[i] = okArr.getInt(i);

                JSONArray ckArr = tl.optJSONArray("cam_keys");
                int[] ck = new int[ckArr != null ? ckArr.length() : 0];
                for (int i = 0; i < ck.length; i++) ck[i] = ckArr.getInt(i);

                timelineScrubber.updateState(frame, start, end, ok, ck);
            }
        } catch (Exception ignored) {}
    }

    // ==================== 100% CUSTOM MONOCHROME POPOVERS, MODALS & TOAST ====================

    private void showStudioToast(String msg) {
        if (msg == null || msg.isEmpty()) return;
        studioToastPill.setText(msg);
        studioToastPill.setVisibility(View.VISIBLE);
        if (hideToastTask != null) uiHandler.removeCallbacks(hideToastTask);
        hideToastTask = () -> studioToastPill.setVisibility(View.GONE);
        uiHandler.postDelayed(hideToastTask, 1800);
    }

    private void dismissPopovers() {
        popoverOverlay.removeAllViews();
        popoverOverlay.setVisibility(View.GONE);
    }

    private void dismissModal() {
        modalOverlay.removeAllViews();
        modalOverlay.setVisibility(View.GONE);
    }

    // ==================== STUDIO LIGHTING & RENDER PANEL (v2.4.0) ====================

    private void showLightingRenderPanel(View anchor) {
        dismissPopovers();
        int[] loc = new int[2];
        anchor.getLocationInWindow(loc);
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int screenH = getResources().getDisplayMetrics().heightPixels;
        int panelW = Math.min(dp(294), screenW - dp(16));
        int left = Math.max(dp(8), Math.min(loc[0], screenW - panelW - dp(8)));
        int top = Math.min(loc[1] + anchor.getHeight() + dp(3), screenH - dp(120));

        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setClickable(true);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(cPanelBg(0xF5));
        bg.setCornerRadius(dp(12));
        bg.setStroke(dp(1), cBorder());
        card.setBackground(bg);
        card.setPadding(dp(10), dp(8), dp(10), dp(10));

        ScrollView scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);

        try {
            JSONObject st = new JSONObject(NativeBridge.getLightingJson());
            int envPreset = st.optInt("env_preset", 0);
            float exp = (float) st.optDouble("exposure", 1.12);
            float ibl = (float) st.optDouble("ibl", 0.94);
            float ao = (float) st.optDouble("ao", 0.86);
            int sunAz = st.optInt("sun_az", 0);
            String resLbl = st.optString("res_label", "720p");
            boolean alphaBg = st.optBoolean("transparent_bg", false);
            boolean clayPass = st.optBoolean("clay_pass", false);
            boolean showGrid = st.optBoolean("show_grid", true);
            JSONArray lights = st.optJSONArray("lights");

            // 1. HDRI Environment Row
            body.addView(makePanelSectionLabel("HDRI"));
            LinearLayout envRow = new LinearLayout(this);
            envRow.setOrientation(LinearLayout.HORIZONTAL);
            String[] envNames = {"Studio", "Sunset", "Night", "Clay"};
            String[] envActs = {"light_env_studio", "light_env_sunset", "light_env_night", "light_env_clay"};
            for (int i = 0; i < 4; i++) {
                final String act = envActs[i];
                final boolean on = (envPreset == i);
                TextView chip = makeStudioToggleChip(envNames[i], on, v -> {
                    dispatchAndNotify(act);
                    showLightingRenderPanel(anchor);
                });
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
                if (i > 0) lp.leftMargin = dp(4);
                envRow.addView(chip, lp);
            }
            body.addView(envRow);

            // 2. Exposure / IBL / Sun Azimuth / AO Row
            LinearLayout expRow = new LinearLayout(this);
            expRow.setOrientation(LinearLayout.HORIZONTAL);
            expRow.setGravity(Gravity.CENTER_VERTICAL);
            expRow.setPadding(0, dp(6), 0, dp(2));
            expRow.addView(makeWinIconCtrl("minus", v -> { dispatchAndNotify("light_exp_down"); showLightingRenderPanel(anchor); }));
            expRow.addView(makeMiniMetric("Exp " + String.format(Locale.US, "%.2f", exp)));
            expRow.addView(makeWinIconCtrl("plus", v -> { dispatchAndNotify("light_exp_up"); showLightingRenderPanel(anchor); }));
            expRow.addView(makeSpacer(dp(6)));
            expRow.addView(makeWinIconCtrl("minus", v -> { dispatchAndNotify("light_ibl_down"); showLightingRenderPanel(anchor); }));
            expRow.addView(makeMiniMetric("IBL " + String.format(Locale.US, "%.2f", ibl)));
            expRow.addView(makeWinIconCtrl("plus", v -> { dispatchAndNotify("light_ibl_up"); showLightingRenderPanel(anchor); }));
            body.addView(expRow);

            LinearLayout envToggleRow = new LinearLayout(this);
// __NEXT_CHUNK__