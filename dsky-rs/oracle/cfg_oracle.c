// cfg_oracle.c — differential oracle for dsky-rs .ini config parsing.
// Contains the stock ParseCfg/xpm2jpg/Inds[] code COPIED VERBATIM from
// /home/erik/workspace/agc-tools-virtualagc/yaDSKY/src/callbacks.c
// (lines 133-192, 530-691 at pinned HEAD), with GTK calls stubbed out.
// The parse logic itself is untouched, so its printf messages and the
// resulting Inds[] table are the oracle for the Rust port.
// Build: gcc -O0 -o /tmp/cfg_oracle cfg_oracle.c
// Run:   /tmp/cfg_oracle LM.ini
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ctype.h>

typedef void GtkWidget;
typedef struct {
  char *GraphicOn;
  char *GraphicOff;
  int Channel;
  int Bitmask;
  int Polarity;
  int State;
  void *Widget;
  int Latched;
  int RowMask;
  int Row;
} Ind_t;

// Harness shims for the GTK environment (NOT part of stock logic).
static void LocateWidgets(GtkWidget *w) { (void)w; }
static void *KeyRelAnnunciator = NULL, *OprErrAnnunciator = NULL;
static char *CurrentKeyRel = NULL, *BlankKeyRel = NULL;
static char *CurrentOprErr = NULL, *BlankOprErr = NULL;
static void *iLastButton = NULL;
int CmOrLm = 0;
#define gtk_image_set_from_file(i, f) ((void)(i), (void)(f))
FILE *rfopen(const char *Filename, const char *mode) { return fopen(Filename, mode); }

// ---- verbatim from callbacks.c: default lamp table ----
Ind_t Inds[14] = {
  {					// 11
    "UplinkActyOn.jpg",
    "UplinkActyOff.jpg",
    011, 04, 0, 0, 0, 0, 0, 0
  },
  {					// 12
    "NoAttOn.jpg",
    "NoAttOff.jpg",
    010, 010, 0, 0, 0, 1, 074000, 060000
  },
  {					// 13
    "StbyOn.jpg",
    "StbyOff.jpg",
    0163, 0400, 0, 0, 0, 0, 0, 0 
  },
  {					// 14
    "KeyRelOn.jpg",
    "KeyRelOff.jpg",
    0163, 020, 0, 0, 0, 0, 0, 0
  },
  {					// 15
    "OprErrOn.jpg",
    "OprErrOff.jpg",
    0163, 0100, 0, 0, 0, 0, 0, 0
  },
  {					// 16
    "PrioDispOn.jpg",
    "PrioDispOff.jpg",
    010, 01, 0, 0, 0, 1, 074000, 060000
  },
  {					// 17
    "NoDapOn.jpg",
    "NoDapOff.jpg",
    010, 02, 0, 0, 0, 1, 074000, 060000
  },
  {					// 21
    "TempOn.jpg",
    "TempOff.jpg",
    011, 010, 0, 0, 0, 0, 0, 0
  },
  {					// 22
    "GimbalLockOn.jpg",
    "GimbalLockOff.jpg",
    010, 040, 0, 0, 0, 1, 074000, 060000
  },
  {					// 23
    "ProgOn.jpg",
    "ProgOff.jpg",
    010, 0400, 0, 0, 0, 1, 074000, 060000
  },
  {					// 24
    "RestartOn.jpg",
    "RestartOff.jpg",
    0163, 0200, 0, 0, 0, 0, 0, 0
  },
  {					// 15
    "TrackerOn.jpg",
    "TrackerOff.jpg",
    010, 0200, 0, 0, 0, 1, 074000, 060000
  },
  {					// 26
    "AltOn.jpg",
    "AltOff.jpg",
    010, 020, 0, 0, 0, 1, 074000, 060000
  },
  {					// 27
    "VelOn.jpg",
    "VelOff.jpg",
    010, 04, 0, 0, 0, 1, 074000, 060000
  }
};

// ---- verbatim from callbacks.c:534 ----
void
xpm2jpg (char *s)
{
  char *ss;
  while (NULL != (ss = strstr (s, ".xpm")))
    {
      ss[1] = 'j';
      ss[2] = 'p';
      ss[3] = 'g';
    }
}

// ---- verbatim from callbacks.c:546 (ParseCfg) ----
int 
ParseCfg (GtkWidget *Widget, char *Filename)
{
  FILE *rfopen (const char *Filename, const char *mode);  Ind_t *Indptr;
  char s[129], *ss, s1[1024], s2[129], s3[129];
  int i, RetVal = 1, IndNum, BitNum, Polarity, Channel, Latched, RowMask, Row;
  FILE *Cfg = NULL;
  LocateWidgets (Widget);
  Cfg = rfopen (Filename, "r");
  if (Cfg == NULL)
    {
      printf ("The specified --cfg file does not exist.\n");
      goto Error;
    }
  s[sizeof (s) - 1] = 0;  
  while (NULL != fgets (s, sizeof (s) - 1, Cfg))
    {
      // Trim off the trailing \n to make it easier to print error messages.
      for (ss = s; *ss; ss++)
        if (*ss == '\n' || *ss == '\r')
	  {
	    *ss = 0;
	    break;
	  }
      if (!strncmp (s, "DEBUG ", 6))
        continue;
      if (!strcmp (s, "LMSIM"))
        {
          CmOrLm = 0;
	  continue;
	}
      if (!strcmp (s, "CMSIM"))
        {
          CmOrLm = 1;
	  continue;
	}
      if (1 == sscanf (s, "PROKEY %s", s2))
        {
	  xpm2jpg (s2);
	  // Look up the widget for the PRO key, and change its graphic.
	  sprintf (s1, "%s%s",
	 	   "", s2);
          gtk_image_set_from_file (iLastButton, s1);
	  continue;
	}  
      if (3 == sscanf (s, "IND %o %s %s", &IndNum, s2, s3))
        {
	  xpm2jpg (s2);
	  xpm2jpg (s3);
	  if (IndNum >= 011 && IndNum <= 017)
	    IndNum -= 011;
	  else if (IndNum >= 021 && IndNum <= 027)
	    IndNum += 7 - 021;
	  else
	    {
	      printf ("Indicator must be 11-17 or 21-27 in \"%s\".\n", s);
	      goto Error;
	    }
	  // Need a better way (or SOME way) to check here for string overflow.
	  sprintf (s1, "%s%s",
	 	   "", s2);
	  Inds[IndNum].GraphicOn = malloc (strlen (s1) + 1);
	  if (Inds[IndNum].GraphicOn == NULL)
	    {
	      printf ("Out of memory.\n");
	      goto Error;
	    }
	  strcpy (Inds[IndNum].GraphicOn, s1);
	  sprintf (s1, "%s%s",
	 	   "", s3);
	  Inds[IndNum].GraphicOff = malloc (strlen (s1) + 1);
	  if (Inds[IndNum].GraphicOff == NULL)
	    {
	      printf ("Out of memory.\n");
	      goto Error;
	    }
	  strcpy (Inds[IndNum].GraphicOff, s3);
	  if (NULL != strstr (s2, "KeyRel") || NULL != strstr (s3, "KeyRel"))
	    {
	      KeyRelAnnunciator = Inds[IndNum].Widget;
	      CurrentKeyRel = BlankKeyRel = Inds[IndNum].GraphicOff;
	    }
	  if (NULL != strstr (s2, "OprErr") || NULL != strstr (s3, "OprErr"))
	    {
	      OprErrAnnunciator = Inds[IndNum].Widget;
	      CurrentOprErr = BlankOprErr = Inds[IndNum].GraphicOff;
	    }
	  continue;
	}
      i = sscanf (s, "CHAN %o %o %d %d %o %o", &IndNum, &Channel, &BitNum, &Polarity, &RowMask, &Row);	
      if (i == 4 || i == 6)
        {
	  if (i == 4)
	    Latched = Row = RowMask = 0;
	  else
	    Latched = 1;
	  if (IndNum >= 011 && IndNum <= 017)
	    IndNum -= 011;
	  else if (IndNum >= 021 && IndNum <= 027)
	    IndNum += 7 - 021;
	  else
	    {
	      printf ("Indicator must be 11-17 or 21-27 in \"%s\".\n", s);
	      goto Error;
	    }
	  if (Channel < 0 || Channel > 255)
	    {
	      printf ("The channel-number must be in the range 0-255 in \"%s\".\n", s);
	      goto Error;
	    }
	  if (BitNum < 1 || BitNum > 15)
	    {
	      printf ("The bit-number must be in the range 1-15 in \"%s\".\n", s);
	      goto Error;
	    }
	  if (Polarity != 0 && Polarity != 1)
	    {
	      printf ("Polarity must be 0 or 1 in \"%s\".\n", s);
	      goto Error;
	    }   
	  BitNum--;  
	  Inds[IndNum].Channel = Channel;
	  Inds[IndNum].Bitmask = (1 << BitNum);
	  Inds[IndNum].Polarity = (Polarity << BitNum);
	  Inds[IndNum].Latched = Latched;
	  Inds[IndNum].RowMask = RowMask;
	  Inds[IndNum].Row = Row;
	  continue;
	}
      for (ss = s; isspace (*ss); ss++);
      if (*ss != 0 && *ss != '#')
        {
	  printf ("Input line not recognized: \"%s\".\n", s);
	  goto Error;
	}
    } 
  // Update all of the indicator legends.  
  for (Indptr = Inds, i = 0; i < 14; Indptr++, i++)
    gtk_image_set_from_file (Indptr->Widget, Indptr->GraphicOff);
  RetVal = 0;  
Error:
  if (Cfg != NULL)
    fclose (Cfg);    
  return (RetVal);
}
// ---- end verbatim ----

int
main (int argc, char **argv)
{
  int i, RetVal;
  // Harness-only: make Widget an index token so the stock lines
  // "KeyRelAnnunciator = Inds[IndNum].Widget" become observable.
  for (i = 0; i < 14; i++)
    Inds[i].Widget = &Inds[i];
  if (argc < 2)
    return 2;
  RetVal = ParseCfg (NULL, argv[1]);
  printf ("RetVal=%d\n", RetVal);
  printf ("CmOrLm=%d\n", CmOrLm);
  printf ("KeyRel=%d\n",
          KeyRelAnnunciator ? (int) ((Ind_t *) KeyRelAnnunciator - Inds) : -1);
  printf ("OprErr=%d\n",
          OprErrAnnunciator ? (int) ((Ind_t *) OprErrAnnunciator - Inds) : -1);
  for (i = 0; i < 14; i++)
    printf ("IND%d %o %o %o %d %o %o %s %s\n", i,
            Inds[i].Channel, Inds[i].Bitmask, Inds[i].Polarity,
            Inds[i].Latched, Inds[i].RowMask, Inds[i].Row,
            Inds[i].GraphicOn, Inds[i].GraphicOff);
  return 0;
}
