-- comp title screen: matte black, a side panel with the comp logo and the
-- menu, profiles on the right (Rebirth's profile list, comp colours).

local t = Def.ActorFrame {
    Name = "UnderlayFile",
    BeginCommand = function(self)
        -- no songs yet: show the core bundle downloads once
        if SONGMAN:GetNumSongGroups() == 0 and not SCUFF.visitedCoreBundleSelect then
            SCUFF.visitedCoreBundleSelect = true
            SCREENMAN:SetNewScreen("ScreenCoreBundleSelect")
        end
    end,
}

-- if you go to the help screen this puts you back on the main menu
SCUFF.helpmenuBackout = "ScreenTitleMenu"

local panelWidth = math.max(SCREEN_WIDTH * 0.34, 360)
local margin = SCREEN_HEIGHT * 0.06
local logoSize = SCREEN_HEIGHT * 0.13
local animationSeconds = 0.25

local scrollerX = margin + 14
local scrollerY = SCREEN_HEIGHT * 0.40
local selectorHeight = 34 / 1080 * SCREEN_HEIGHT
local choiceTable = strsplit(THEME:GetMetric("ScreenTitleMenu", "ChoiceNames"), ",")

-- background
t[#t + 1] = Def.Quad {
    Name = "BG",
    InitCommand = function(self)
        self:halign(0):valign(0)
        self:zoomto(SCREEN_WIDTH, SCREEN_HEIGHT)
        self:playcommand("ColorConfigUpdated")
    end,
    ColorConfigUpdatedMessageCommand = function(self)
        self:diffuse(COLORS:getTitleColor("UnderlayBackground"))
        self:diffusealpha(1)
    end,
}

t[#t + 1] = COMP.snowLayer()

-- left panel
t[#t + 1] = Def.ActorFrame {
    Name = "LeftSide",
    InitCommand = function(self)
        self:x(-panelWidth)
    end,
    BeginCommand = function(self)
        self:decelerate(animationSeconds)
        self:x(0)
    end,

    Def.Quad {
        Name = "Panel",
        InitCommand = function(self)
            self:halign(0):valign(0)
            self:zoomto(panelWidth, SCREEN_HEIGHT)
            self:playcommand("ColorConfigUpdated")
        end,
        ColorConfigUpdatedMessageCommand = function(self)
            self:diffuse(COLORS:getMainColor("SecondaryBackground"))
            self:diffusealpha(0.92)
        end,
    },
    Def.Quad {
        Name = "Edge",
        InitCommand = function(self)
            self:halign(0):valign(0)
            self:x(panelWidth - 2)
            self:zoomto(2, SCREEN_HEIGHT)
            self:playcommand("ColorConfigUpdated")
        end,
        ColorConfigUpdatedMessageCommand = function(self)
            self:diffuse(COMP.getAccentColor())
            self:diffusealpha(0.85)
        end,
    },

    Def.ActorFrame {
        Name = "LogoFrame",
        InitCommand = function(self)
            self:xy(margin, margin)
        end,
        Def.Sprite {
            Name = "Logo",
            Texture = THEME:GetPathG("", "comp logo"),
            InitCommand = function(self)
                self:halign(0):valign(0)
                self:zoomto(logoSize, logoSize)
            end,
        },
        LoadFont("Menu Bold") .. {
            Name = "GameName",
            InitCommand = function(self)
                self:halign(0):valign(0.5)
                self:xy(logoSize + margin * 0.4, logoSize * 0.42)
                self:zoom(1.1)
                self:settext("comp")
                self:playcommand("ColorConfigUpdated")
            end,
            ColorConfigUpdatedMessageCommand = function(self)
                self:diffuse(COLORS:getTitleColor("PrimaryText"))
            end,
        },
        LoadFont("Menu Normal") .. {
            Name = "Tagline",
            InitCommand = function(self)
                self:halign(0):valign(0.5)
                self:xy(logoSize + margin * 0.4, logoSize * 0.78)
                self:zoom(0.42)
                self:maxwidth((panelWidth - logoSize - margin * 2) / 0.42)
                self:settext("4K stats and dans, offline")
                self:playcommand("ColorConfigUpdated")
            end,
            ColorConfigUpdatedMessageCommand = function(self)
                self:diffuse(COLORS:getTitleColor("SecondaryText"))
            end,
        },
    },

    LoadFont("Menu Normal") .. {
        Name = "Version",
        InitCommand = function(self)
            self:halign(0):valign(1)
            self:xy(margin, SCREEN_HEIGHT - margin * 0.6)
            self:zoom(0.36)
            self:maxwidth((panelWidth - margin * 2) / 0.36)
            self:settextf("comp v%s  \194\183  based on Etterna %s", getThemeVersion(), GAMESTATE:GetEtternaVersion())
            self:playcommand("ColorConfigUpdated")
        end,
        ColorConfigUpdatedMessageCommand = function(self)
            self:diffuse(COLORS:getTitleColor("SecondaryText"))
        end,
    },
}

-- the highlight that follows the selected menu item
t[#t + 1] = Def.ActorFrame {
    Name = "SelectionFrame",
    BeginCommand = function(self)
        -- positions relative to the engine's scroller (see Rebirth's title)
        local scr = SCREENMAN:GetTopScreen():GetChild("Scroller")
        self:SetFakeParent(scr)
        scr:decelerate(animationSeconds)
        scr:x(scrollerX)
        scr:y(scrollerY)
    end,
    MenuSelectionChangedMessageCommand = function(self)
        local i = self:GetFakeParent():GetDestinationItem() + 1
        local item = self:GetFakeParent():GetChild("ScrollChoice" .. choiceTable[i])
        if item == nil then return end
        self:finishtweening()
        self:linear(0.05)
        self:y(item:GetY())
    end,

    Def.Quad {
        Name = "Highlight",
        InitCommand = function(self)
            self:halign(0)
            self:x(-14)
            self:zoomto(panelWidth - scrollerX - margin * 0.5 + 14, selectorHeight)
            self:playcommand("ColorConfigUpdated")
        end,
        ColorConfigUpdatedMessageCommand = function(self)
            self:diffuse(COLORS:getMainColor("PrimaryText"))
            self:diffusealpha(0.06)
        end,
    },
    Def.Quad {
        Name = "Bar",
        InitCommand = function(self)
            self:halign(0)
            self:x(-14)
            self:zoomto(4, selectorHeight)
            self:playcommand("ColorConfigUpdated")
        end,
        ColorConfigUpdatedMessageCommand = function(self)
            self:diffuse(COMP.getAccentColor())
        end,
    },
}

return t
