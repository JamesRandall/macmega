; Comets: a small game. The directions fly, and A, B or C fires: hold it.
; Big ones break in two. START begins; until then, it plays by itself.
;
; The best score's kept in the cartridge, so it's there next time.

NAME    macro
        dc.b    'COMETS'
        endm
SAVES   equ     64              ; bytes, on every other address

        include "lib/start.i"

SHIP    equ     TILES
FLAME   equ     SHIP+8
SHOT    equ     FLAME+4
BIG     equ     SHOT+2
SMALL   equ     BIG+64
BANG    equ     SMALL+16
STARS   equ     BANG+64         ; 32 across and 8 down
LAND    equ     STARS+256       ; 5 down

SHOTS   equ     8
ROCKS   equ     16
BANGS   equ     8

; Things: x and y in 16ths of a dot, how they go, and what they are (0 for nothing).
        rsreset
X       rs.w    1
Y       rs.w    1
GoX     rs.w    1
GoY     rs.w    1
What    rs.w    1               ; 1 small, 2 big; or how long a bang's been
THING   rs.w    0

        rsset   Mine
Ship    rs.b    THING
Shots   rs.b    THING*SHOTS
Rocks   rs.b    THING*ROCKS
Booms   rs.b    THING*BANGS
Score   rs.l    1               ; eight digits, as they look in hex
Best    rs.l    1
Lives   rs.w    1
Playing rs.w    1               ; whether somebody is
Safe    rs.w    1               ; frames that nothing can hurt it
Cool    rs.w    1               ; and until it can fire
Level   rs.w    1               ; how fast they come: it goes up
Points  rs.l    1               ; to add to the score
Hold    rs.b    1               ; what's held, by somebody or by nobody

at      macro
        move.l  #$40000000+((((\1)+(\2)*WIDE+(\3)*2)&$3FFF)<<16)+((\1)>>14),a0
        endm
strip   macro                   ; plane, row, first tile, how many rows
        at      \1,\2,0
        move.w  #\3,d2
        moveq   #32,d0
        moveq   #\4,d1
        bsr     Lay
        at      \1,\2,32
        move.w  #\3,d2
        moveq   #32,d0
        moveq   #\4,d1
        bsr     Lay
        endm

Main:   VRAM    TILES*32
        lea     ShipTiles,a0
        move.l  #SceneEnd-ShipTiles,d0
        bsr     Copy
        CRAM    0
        lea     Palette,a0
        move.l  #128,d0
        bsr     Copy
        strip   PLANE_B,0,$2000+STARS,8
        strip   PLANE_B,8,$2800+STARS,8
        strip   PLANE_B,16,$3000+STARS,8
        strip   PLANE_B,24,$3800+STARS,8
        strip   PLANE_A,23,$2000+LAND,5
        at      PLANE_A,1,1
        move.l  a0,VDP_CTRL
        lea     Words,a0
        move.w  #$8000,d1
        bsr     Print

        ; What was the best? (Memory on the odd bytes of a long way up.)
        lea     $200001,a0
        movep.l 0(a0),d0
        movep.l 8(a0),d1
        cmp.l   #'COMT',d0
        beq.s   .was
        move.l  #'COMT',d0
        movep.l d0,0(a0)
        move.l  #$1000,d1
        movep.l d1,8(a0)
.was:   move.l  d1,Best
        bsr     NewGame
        clr.w   Playing
        bsr     Show
        bsr     Begin

.loop:  bsr     Buttons
        bsr     Fly
        bsr     Move
        bsr     Hits
        bsr     Show
        bsr     Wait
        bra.s   .loop

NewGame:
        clr.l   Score
        move.w  #3,Lives
        clr.w   Level
        lea     Shots,a0
        move.w  #(SHOTS+ROCKS+BANGS)*THING/2-1,d0
.clear: clr.w   (a0)+
        dbf     d0,.clear
NewShip:
        move.w  #40*16,Ship+X
        move.w  #100*16,Ship+Y
        move.w  #1,Ship+What
        move.w  #120,Safe
        rts

Buttons:
        btst    #PAD_START,Pressed
        beq.s   .same
        bsr     NewGame
        move.w  #1,Playing
        moveq   #3,d0
        bsr     Effect
.same:  move.b  Pad,Hold
        tst.w   Playing
        bne.s   .done
        ; By itself: level with whatever's nearest, and firing.
        moveq   #1<<PAD_B,d0
        lea     Rocks,a0
        move.w  #$7FFF,d1
        move.w  #90*16,d2
        moveq   #ROCKS-1,d3
.near:  tst.w   What(a0)
        beq.s   .next
        move.w  X(a0),d4
        cmp.w   #70*16,d4
        blt.s   .next
        cmp.w   d1,d4
        bge.s   .next
        move.w  d4,d1
        move.w  Y(a0),d2
.next:  lea     THING(a0),a0
        dbf     d3,.near
        sub.w   Ship+Y,d2
        cmp.w   #48,d2
        blt.s   .up
        bset    #PAD_DOWN,d0
.up:    cmp.w   #-48,d2
        bgt.s   .so
        bset    #PAD_UP,d0
.so:    move.b  d0,Hold
.done:  rts

Fly:    lea     Ship,a0
        tst.w   What(a0)
        beq     .none
        move.b  Hold,d0
        moveq   #36,d1
        btst    #PAD_UP,d0
        beq.s   .down
        sub.w   d1,Y(a0)
.down:  btst    #PAD_DOWN,d0
        beq.s   .left
        add.w   d1,Y(a0)
.left:  btst    #PAD_LEFT,d0
        beq.s   .right
        sub.w   d1,X(a0)
.right: btst    #PAD_RIGHT,d0
        beq.s   .edges
        add.w   d1,X(a0)
.edges: cmp.w   #8*16,X(a0)
        bge.s   .x
        move.w  #8*16,X(a0)
.x:     cmp.w   #280*16,X(a0)
        ble.s   .x2
        move.w  #280*16,X(a0)
.x2:    cmp.w   #24*16,Y(a0)
        bge.s   .y
        move.w  #24*16,Y(a0)
.y:     cmp.w   #180*16,Y(a0)
        ble.s   .y2
        move.w  #180*16,Y(a0)
.y2:    tst.w   Safe
        beq.s   .gun
        subq.w  #1,Safe
.gun:   tst.w   Cool
        beq.s   .ready
        subq.w  #1,Cool
        bra.s   .none
.ready: and.b   #(1<<PAD_A)|(1<<PAD_B)|(1<<PAD_C),d0
        beq.s   .none
        lea     Shots,a1
        moveq   #SHOTS-1,d1
.free:  tst.w   What(a1)
        beq.s   .fire
        lea     THING(a1),a1
        dbf     d1,.free
.none:  rts
.fire:  move.w  X(a0),d0
        add.w   #28*16,d0
        move.w  d0,X(a1)
        move.w  Y(a0),d0
        add.w   #5*16,d0
        move.w  d0,Y(a1)
        move.w  #7*16,GoX(a1)
        clr.w   GoY(a1)
        move.w  #1,What(a1)
        move.w  #9,Cool
        moveq   #1,d0
        bra     Effect

; Everything goes the way it's going; and there are more, sooner and sooner.
Move:   lea     Shots,a0
        moveq   #SHOTS+ROCKS-1,d7
.each:  tst.w   What(a0)
        beq.s   .next
        move.w  GoX(a0),d0
        add.w   d0,X(a0)
        move.w  GoY(a0),d0
        add.w   d0,Y(a0)
        cmp.w   #330*16,X(a0)
        bgt.s   .gone
        cmp.w   #-32*16,X(a0)
        blt.s   .gone
        cmp.w   #-32*16,Y(a0)
        blt.s   .gone
        cmp.w   #200*16,Y(a0)
        ble.s   .next
.gone:  clr.w   What(a0)
.next:  lea     THING(a0),a0
        dbf     d7,.each
        lea     Booms,a0
        moveq   #BANGS-1,d7
.boom:  tst.w   What(a0)
        beq.s   .still
        subq.w  #1,What(a0)
.still: lea     THING(a0),a0
        dbf     d7,.boom

        move.w  Frame+2,d0
        and.w   #$FF,d0
        bne.s   .more
        cmp.w   #30,Level
        bge.s   .more
        addq.w  #1,Level
.more:  bsr     Random
        swap    d0
        and.w   #$7F,d0
        move.w  Level,d1
        lsr.w   #2,d1
        addq.w  #3,d1
        cmp.w   d1,d0
        bge.s   .done
        bsr     NewRock
        bne.s   .done
        move.w  #325*16,X(a1)
        bsr     Random
        lsr.l   #8,d0
        and.l   #$FFFF,d0
        divu    #150*16,d0
        swap    d0
        add.w   #20*16,d0
        move.w  d0,Y(a1)
        bsr     Random
        swap    d0
        move.w  d0,d1
        and.w   #31,d1
        add.w   #20,d1
        add.w   Level,d1
        neg.w   d1
        move.w  d1,GoX(a1)
        lsr.w   #8,d0
        and.w   #15,d0
        subq.w  #8,d0
        move.w  d0,GoY(a1)
        move.w  #2,What(a1)
.done:  rts

; Somewhere for another, at a1; or not equal if there's no more room.
NewRock:
        lea     Rocks,a1
        moveq   #ROCKS-1,d1
.each:  tst.w   What(a1)
        beq.s   .done
        lea     THING(a1),a1
        dbf     d1,.each
        moveq   #1,d1
.done:  rts

; Shots against rocks, and rocks against the ship.
Hits:   lea     Rocks,a0
        moveq   #ROCKS-1,d7
.rock:  move.w  What(a0),d6
        beq     .next
        lsl.w   #7,d6           ; half as big as it is, in 16ths: 8 or 16 dots
        move.w  X(a0),d4
        add.w   d6,d4
        move.w  Y(a0),d5        ; its middle
        add.w   d6,d5
        lea     Shots,a2
        moveq   #SHOTS-1,d3
.shot:  tst.w   What(a2)
        beq.s   .miss
        move.w  X(a2),d0
        add.w   #8*16,d0
        sub.w   d4,d0
        bpl.s   .right
        neg.w   d0
.right: move.w  Y(a2),d1
        add.w   #4*16,d1
        sub.w   d5,d1
        bpl.s   .below
        neg.w   d1
.below: cmp.w   d6,d0
        bgt.s   .miss
        cmp.w   d6,d1
        ble.s   .hit
.miss:  lea     THING(a2),a2
        dbf     d3,.shot
        ; The ship's 32 by 16, and lets a little go by.
        tst.w   Ship+What
        beq.s   .next
        tst.w   Safe
        bne.s   .next
        move.w  Ship+X,d0
        add.w   #14*16,d0
        sub.w   d4,d0
        bpl.s   .far
        neg.w   d0
.far:   sub.w   #9*16,d0
        cmp.w   d6,d0
        bgt.s   .next
        move.w  Ship+Y,d0
        add.w   #8*16,d0
        sub.w   d5,d0
        bpl.s   .low
        neg.w   d0
.low:   sub.w   #3*16,d0
        cmp.w   d6,d0
        bgt.s   .next
        bsr     Lost
        bra.s   .next
.hit:   clr.w   What(a2)
        bsr     Broken
.next:  lea     THING(a0),a0
        dbf     d7,.rock
        rts

; The rock at a0's been shot: ten for a big one, and fifty for a small.
Broken: bsr     Boom
        moveq   #2,d0
        bsr     Effect
        moveq   #$50,d1
        cmp.w   #2,What(a0)
        bne.s   .small
        moveq   #$10,d1
        ; Two halves, one up and one down.
        bsr.s   .half
        neg.w   GoY(a0)
        subq.w  #8,GoY(a0)
        bsr.s   .half
.small: clr.w   What(a0)
        tst.w   Playing
        beq.s   .free
        lea     Score+4,a1      ; counting in tens
        lea     Points+4,a2
        clr.l   -4(a2)
        move.b  d1,-1(a2)
        and.b   #$EF,ccr
        abcd    -(a2),-(a1)
        abcd    -(a2),-(a1)
        abcd    -(a2),-(a1)
        abcd    -(a2),-(a1)
.free:  rts
.half:  move.w  d1,-(sp)
        bsr     NewRock
        bne.s   .full
        move.w  X(a0),X(a1)
        add.w   #8*16,X(a1)
        move.w  Y(a0),Y(a1)
        add.w   #8*16,Y(a1)
        move.w  GoX(a0),GoX(a1)
        move.w  GoY(a0),GoY(a1)
        add.w   #14,GoY(a1)
        move.w  #1,What(a1)
.full:  move.w  (sp)+,d1
        rts

; Something goes up, where a0 is.
Boom:   lea     Booms,a1
        moveq   #BANGS-1,d1
.each:  tst.w   What(a1)
        beq.s   .here
        lea     THING(a1),a1
        dbf     d1,.each
        rts
.here:  move.w  X(a0),X(a1)
        move.w  Y(a0),Y(a1)
        cmp.w   #2,What(a0)
        beq.s   .big
        sub.w   #8*16,X(a1)
        sub.w   #8*16,Y(a1)
.big:   move.w  #23,What(a1)
        rts

Lost:   move.l  a0,-(sp)
        lea     Ship,a0
        bsr.s   Boom
        moveq   #2,d0
        bsr     Effect
        bsr     NewShip
        move.l  (sp)+,a0
        tst.w   Playing
        beq.s   .done
        subq.w  #1,Lives
        bne.s   .done
        clr.w   Playing         ; that's that
        move.l  Score,d0
        cmp.l   Best,d0
        bls.s   .done
        move.l  d0,Best
        lea     $200001,a1
        movep.l d0,8(a1)
.done:  rts

; Everything there is, as sprites; and how far every line's gone.
Show:   lea     Sprites,a1
        moveq   #1,d5
        move.l  Frame,d7
        tst.w   Safe
        beq.s   .ship
        btst    #2,d7           ; it flickers while it's safe
        bne.s   .shots
.ship:  lea     Ship,a0
        move.w  #$0D00,d2
        move.w  #$C000+SHIP,d3
        bsr     Put
        move.w  X(a0),d0
        lsr.w   #4,d0
        add.w   #128-14,d0
        move.w  Y(a0),d1
        lsr.w   #4,d1
        add.w   #128+6,d1
        move.w  d1,(a1)+
        move.w  #$0400,d2
        add.w   d5,d2
        addq.w  #1,d5
        move.w  d2,(a1)+
        move.w  d7,d3
        and.w   #2,d3
        add.w   #$C000+FLAME,d3
        move.w  d3,(a1)+
        move.w  d0,(a1)+
.shots: lea     Shots,a0
        moveq   #SHOTS-1,d6
.shot:  tst.w   What(a0)
        beq.s   .none
        move.w  #$0400,d2
        move.w  #$C000+SHOT,d3
        bsr     Put
.none:  lea     THING(a0),a0
        dbf     d6,.shot
        moveq   #ROCKS-1,d6
.rock:  move.w  What(a0),d0
        beq.s   .next
        move.w  d7,d1           ; they turn, each in its own time
        add.w   d6,d1
        add.w   d6,d1
        lsr.w   #3,d1
        and.w   #3,d1
        cmp.w   #2,d0
        beq.s   .big
        lsl.w   #2,d1
        move.w  #$0500,d2
        move.w  #$C000+SMALL,d3
        bra.s   .turn
.big:   lsl.w   #4,d1
        move.w  #$0F00,d2
        move.w  #$C000+BIG,d3
.turn:  add.w   d1,d3
        bsr     Put
.next:  lea     THING(a0),a0
        dbf     d6,.rock
        moveq   #BANGS-1,d6
.boom:  move.w  What(a0),d0
        beq.s   .no
        moveq   #23,d3
        sub.w   d0,d3
        divu    #6,d3
        lsl.w   #4,d3
        add.w   #$C000+BANG,d3
        move.w  #$0F00,d2
        bsr.s   Put
.no:    lea     THING(a0),a0
        dbf     d6,.boom
        cmp.l   #Sprites,a1
        bne.s   .some
        clr.l   (a1)+           ; nothing: one that's off the top
        clr.l   (a1)+
.some:  clr.b   -5(a1)

        ; The stars are three deep, a line at a time. The ground's nearest.
        lea     Across,a1
        lea     Speeds(pc),a2
        neg.w   d7
        move.w  #183,d6
        moveq   #0,d3
.line:  move.w  d3,d0
        and.w   #7,d0
        move.b  (a2,d0.w),d0
        move.w  d7,d1
        asr.w   d0,d1
        moveq   #0,d2
        move.w  d1,d2
        move.l  d2,(a1)+
        addq.w  #1,d3
        dbf     d6,.line
        move.w  d7,d1
        add.w   d1,d1
        swap    d1
        move.w  d7,d1
        asr.w   #3,d1
        moveq   #39,d6
.land:  move.l  d1,(a1)+
        dbf     d6,.land
        rts
Speeds: dc.b    3,1,2,3,0,2,1,3

; A sprite for the thing at a0: d2's its size, and d3 its tiles.
Put:    move.w  Y(a0),d0
        asr.w   #4,d0
        add.w   #128,d0
        move.w  d0,(a1)+
        add.w   d5,d2
        addq.w  #1,d5
        move.w  d2,(a1)+
        move.w  d3,(a1)+
        move.w  X(a0),d0
        asr.w   #4,d0
        add.w   #128,d0
        move.w  d0,(a1)+
        rts

Blank:  at      PLANE_A,1,7
        move.l  a0,VDP_CTRL
        move.l  Score,d1
        bsr.s   Number
        at      PLANE_A,1,22
        move.l  a0,VDP_CTRL
        move.l  Best,d1
        bsr.s   Number
        at      PLANE_A,1,38
        move.l  a0,VDP_CTRL
        move.w  Lives,d0
        add.w   #$8000+16,d0
        move.w  d0,VDP_DATA
        ; The invitation goes when it's taken, and winks until then.
        at      PLANE_A,13,13
        move.l  a0,VDP_CTRL
        lea     Begins,a0
        move.w  #$8000,d1
        tst.w   Playing
        bne.s   .wipe
        btst    #5,Frame+3
        beq     Print
.wipe:  lea     Nothing,a0
        bra     Print
Line:   rts

; Eight digits of d1.
Number: moveq   #7,d2
.each:  rol.l   #4,d1
        move.w  d1,d0
        and.w   #15,d0
        add.w   #$8000+16,d0
        move.w  d0,VDP_DATA
        dbf     d2,.each
        rts

Words:  dc.b    'SCORE           BEST           SHIPS',0
Begins: dc.b    'START TO PLAY',0
Nothing: dc.b   '             ',0
        even

Palette:
        rgb     $000000,$FFFFFF,$6D0000,0,0,0,0,0,0,0,0,0,0,0,0,0
        rgb     0,$FFFFFF,$91B6FF,$4848DA,$24246D,$FF6D48,$B62424,$6D0024,$240024,0,0,0,0,0,0,0
        rgb     0,$FFFFFF,$DADAFF,$9191B6,$48486D,$FF2424,$910000,$48B6FF,$FFDA48,$FF6D00,$2448DA,$FFDAB6,$DA916D,$916D6D,$6D4848,$24246D
        rgb     0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0

        include "lib/comets.i"

Song:   z80     $C00
        include "lib/chase.z"
        endz80
SongEnd:
